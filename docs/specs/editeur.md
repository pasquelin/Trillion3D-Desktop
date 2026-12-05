# Spec — Éditeur (architecture, interface, édition de propriétés, transactions, mode Play)

| | |
|---|---|
| **Chantier** | P3b |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 (sections 17 et 18 ajoutées le 2026-11-30 ; la 18 corrigée le même jour après la relecture de conformité ; 18.19 ajoutée le 2026-12-04 ; section 19 ajoutée le 2026-12-05, DEC-290) |
| **Modules UE parcourus** | UnrealEd, LevelEditor, PropertyEditor, EditorFramework, ContentBrowser, ContentBrowserData, Slate, SlateCore, SlateRHIRenderer, CoreUObject, Core, Engine (clients de vue), Launch, InteractiveToolsFramework, TypedElementFramework, TypedElementRuntime, SourceControl, DirectoryWatcher ; plugins expérimentaux d'automatisation (présence et esprit seulement) ; pour la section 17 : ApplicationCore (Windows, Mac, Linux), MainFrame, Settings, EditorSettingsViewer, ProjectSettingsViewer, DesktopPlatform, MacMenu, AppFramework ; pour la section 18 : InputBindingEditor, DetailCustomizations, InternationalizationSettings (réglage de région : son libellé, sa case et sa clé de configuration), WorkspaceMenuStructure (groupes du menu des fenêtres), ToolWidgets (boîtes de dialogue personnalisées) ; pour 18.19 : SceneOutliner, StatusBar, ToolMenus ; pour la section 19 (5 décembre 2026) : Slate (ancrage, mise en page), LevelEditor (disposition par défaut, dispositions de vues, commandes), UnrealEd (client de vue, aimantation, copie, suppression, enregistrement automatique, grille), SceneOutliner, PropertyEditor, InteractiveToolsFramework et EditorInteractiveToolsFramework (manipulateur), Renderer (contour de sélection), Launch (mode sans fenêtre) |
| **Design associé** | `docs/design/editeur.md` (P3b) ; `docs/design/editeur-complet.md` et `docs/design/mode-play.md` (P8) |

## 1. Périmètre

Le premier éditeur est conçu en P3b ; l'éditeur complet et le mode Play le sont en P8.

Cette spec décrit l'éditeur d'Unreal tel qu'il se comporte : sa place dans le process, la boucle d'une frame d'éditeur, le cadre d'interface Slate (mise à jour, invalidation, dessin, composition de la vue 3D), l'édition de propriétés pilotée par la réflexion, le système de transactions (annuler et rétablir), la sélection, les outils, modes et manipulateurs, les commandes d'interface et raccourcis, le mode Play (dans l'éditeur, nouvelle fenêtre, nouveau process, plusieurs clients), et, au niveau du rôle seulement, les éditeurs d'assets, le navigateur de contenu, la sauvegarde, le contrôle de source, le réimport automatique et le rechargement des assets.

Renvois : build et rechargement à chaud du code (`modules-et-build`), cook et registre d'assets (`assets-registre-et-cook`), scripting et automatisation de l'éditeur (`pilotage-et-automatisation`), modèle objet, réflexion, ramasse-miettes (`core-modele-objet`), boucle de frame (`core-boucle-de-frame`), présentation (`presentation-et-latence`), RHI (`rhi`).

La section 17 décrit l'éditeur comme application de bureau (fenêtres, en-têtes, menus, dialogues, surfaces ouvertes par-dessus le contenu, notifications, glisser-déposer, écrans multiples) sur Windows, macOS et Linux ; le docking y est lu seulement pour ce qui crée, place et enregistre des fenêtres.

Hors lecture : docking et gestion des onglets (hors fenêtres, voir section 17), éditeurs d'assets spécialisés (matériaux, animation, Blueprint, Sequencer), World Partition éditeur, pipeline d'import, VR, mobile. Les points non lus sont repris en section 15.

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

- Non lus : éditeurs d'assets spécialisés (P8) ; le docking est lu en 19.1 (disposition, points d'accroche, glisser, enregistrement ; restent le menu des fenêtres, les dispositions nommées, la fermeture des tiroirs) ; World Partition et instances de niveau côté éditeur ; pipeline d'import ; vignettes en détail (la navigation au clavier d'une grille est lue en 18.2) ; accessibilité et saisie de texte (la saisie d'un champ de nombre et la validation d'un champ à la perte du focus sont lues en 18.1 et 18.5 ; la méthode de saisie, l'accessibilité et le texte multiligne restent non lus).
- Non lus ou peu lus, et dont les designs de P3b auront besoin : la relecture de début de chantier doit les lire d'abord.
  - **lus le 5 décembre 2026 (19.1 à 19.5)** : panneaux ancrables et disposition persistée (19.1) ; arbre de scène (19.2 ; colonnes et filtres lus en 20.3 ; restent les mondes partitionnés) ; manipulateurs : aimantation, repères, modes (19.3 ; tracé de l'ancien manipulateur, transaction du glissement et Alt-glisser lus en 20.1) ; navigation de caméra et vues multiples (19.4 ; orbite, vol touche par touche et signets lus en 20.2 ; reste le pilotage d'un acteur) ; raccourcis et leurs contextes (19.5 ; la liste de commandes est en 18.19) ;
  - éditeurs d'assets spécialisés (P8) ;
  - navigateur de contenu ;
  - extensibilité (ajout de panneaux, menus, outils par des modules : P8) ;
  - manques non annoncés jusqu'ici, **lus le 5 décembre 2026** : les opérations structurelles sur la scène (créer, supprimer, parenter, dupliquer, copier-coller, déposer un asset dans la vue) et leur annulation (19.6 ; enfants d'un acteur supprimé lus en 20.7 ; reste la commande de duplication en détail) ; le dessin propre à l'éditeur dans la vue 3D (19.7 : contour de sélection, grille, icônes ; tracé du manipulateur en 20.1) ; le routage des entrées de l'interface vers la vue 3D (18.19 et, pour la souris, la molette et le curseur, spec de l'interface § 18.4) ; le catalogue de l'inspecteur (19.8 : métadonnées numériques, conditions d'édition, tableaux, valeurs mixtes ; couleurs, vecteurs, transformations, structures et tri des catégories lus en 20.4 ; restent les éditeurs d'objets et les personnalisations d'autres types) ; le document de scène (19.9 : état modifié, enregistrement, enregistrement automatique ; ouverture d'un niveau, contrôle de source et restauration après plantage lus en 20.5) ; ce qui tourne sans interface en mode sans fenêtre (19.10 ; script Python et option sans surveillance lus en 20.6 ; restent la cuisson et la liste des modules chargés).
- `[à vérifier]` : valeur par défaut du temps réel des viewports de niveau (réglage persisté par viewport, non relu jusqu'à la valeur).
- `[à vérifier]` : plafond de cadence d'un éditeur inactif au premier plan (seule la baisse hors premier plan à 3 images par seconde, sous réglage actif, est lue).
- `[à vérifier]` : activation de l'invalidation globale par configuration de plateforme ou de projet ; aucune surcharge trouvée dans les configurations de base, mais d'autres couches peuvent l'activer.
- `[à vérifier]` : la fenêtre d'historique d'annulation (module séparé) ; seule son existence est constatée.
- `[à vérifier]` : coût réel de la relecture du pick ; seul le mécanisme (attente de toutes les commandes de rendu) est lu.
- `[à vérifier]` : le script Python expose-t-il une portée de transaction ? Une portée nommée existe dans le plugin Python, non relue en détail.
- Lecture étroite de la section 18 (2026-11-30) : sept comportements de pièces d'interface (champ de nombre, grille de vignettes, bande d'onglets, capture de raccourci, sortie d'un champ, liste déroulante, sélecteur de couleur) ; le reste du navigateur de contenu, des raccourcis et des onglets demeure non lu.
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

Trous à ne pas reproduire : commandes d'interface fermées (pas de nom, d'arguments ni de résultat), absence de lecture de l'historique et de la sélection par commande, impossibilité de piloter les réglages de Play sans interface, dialogues modaux dans les chemins de sauvegarde et de rechargement, absence d'abonnement externe aux événements d'éditeur. Les actions de fenêtre (ouvrir un réglage, placer une fenêtre, lister les fenêtres) sont inventoriées en 17.10.

## 17. L'éditeur comme application de bureau : fenêtres et surfaces du système

Section ajoutée le 2026-11-30, à la demande du mainteneur (DEC-275 : l'éditeur est une application native qui utilise le système, avec pour référence de comportement l'éditeur d'Unreal). Elle décrit ce que fait l'éditeur d'Unreal en tant qu'application de bureau, sur Windows, macOS et Linux, tel que le source le montre. Elle ne décide rien pour notre moteur.

Méthode et lecture : source lu seulement, rien lancé. La colonne « Source » renvoie aux repères L17-n de la trace locale de lecture (fichiers, fonctions et lignes), conformément à la règle d'écriture des specs ; aucun nom de fichier ni de classe n'est donné ici. Les consoles de jeu, Android, iOS et la réalité virtuelle ne sont pas lus. Les noms de bibliothèques ou de systèmes (SDL, OLE, Wayland, X11, Cocoa) sont ceux des systèmes eux-mêmes, pas ceux d'Unreal.

Une idée reçue à corriger d'entrée : Unreal n'a pas de « fenêtre du système avec barre de titre du système ». Toutes ses fenêtres de bureau sont des fenêtres du système sans bandeau de titre natif, dont l'en-tête est dessiné par son cadre d'interface Slate ; ce que le système fait pour elles (déplacer, redimensionner, agrandir, menu système, cadre) est obtenu en répondant au système sur la zone sous le pointeur. C'est exactement ce que le mainteneur demande pour notre éditeur (en-tête à nous, boutons du système dans cet en-tête) ; la spec montre comment Unreal s'y prend sur chaque système et ce qui y est fragile.

### 17.1 La fenêtre principale et son en-tête

| Point | Windows | macOS | Linux | Source |
|---|---|---|---|---|
| Barre de titre | Dessinée par Slate : 34 unités de haut (valeur figée), fond actif ou inactif, titre centré (depuis Windows 8), icône d'application à gauche. Aucune fenêtre lue ne demande la barre native (l'option existe, valeur par défaut : non). | Dessinée par Slate dans la même bande, titre centré ; le système fournit les trois boutons ronds. | Dessinée par Slate, titre à gauche (défaut générique). | L17-1, L17-5, L17-6 |
| Création de la fenêtre | Créée comme fenêtre « surgissante » sans cadre, puis passée en style « légende + menu système + cadre épais + boutons réduire et agrandir » sans les afficher : le système garde ainsi déplacement, redimensionnement, animations et ancrage de bord, alors que le dessin du cadre est coupé (rendu non client désactivé, peinture non client interceptée). | Créée comme fenêtre « titrée » à contenu pleine taille, barre de titre transparente, titre masqué, fond clair avec ombre du système. | Fenêtre SDL sans bordure, redimensionnable si la définition le demande ; X11 et Wayland. | L17-2, L17-3, L17-4 |
| Boutons de fenêtre (réduire, agrandir ou restaurer, fermer) | Dessinés par Slate : trois boutons à images pour repos, survol, appui et désactivé ; réduire et agrandir appellent la fenêtre native ; fermer demande la destruction de la fenêtre. Pas de bouton quitter le plein écran fenêtré : le bouton agrandir en tient lieu. | Boutons du système, dessinés par lui par-dessus le contenu ; l'éditeur réserve 64 sur 10 unités à gauche (valeur figée) et aligne le menu sur eux. Les boutons peuvent être cachés pour une fenêtre. Plein écran natif disponible. | Dessinés par Slate comme sur Windows. | L17-3, L17-7 |
| Déplacer la fenêtre | Le système déplace seul : à chaque test de zone, l'application demande à Slate la zone sous le pointeur et répond par le code de « légende » ; le système gère aussi le double clic sur la légende (agrandir ou restaurer), la boucle de déplacement, le clic droit (menu système). | Pas de test de zone par le système : à chaque mouvement de souris, l'éditeur interroge Slate et règle la fenêtre « déplaçable » et « déplaçable par le fond » selon que la zone est la légende ou un bord ; le clic suivant déplace alors la fenêtre. | SDL demande la zone à chaque test ; seule la zone « légende » répond « déplaçable » ; le gestionnaire de fenêtres fait le reste. | L17-2, L17-3, L17-4 |
| Redimensionner | Cadre épais du système ; l'application répond par les 8 codes de bord et de coin ; taille minimale et maximale données au système. Pendant le redimensionnement, l'application attend la prochaine synchronisation verticale du compositeur du système avant de rendre la main au système. | Redimensionnement par le système (fenêtre déclarée redimensionnable) ; un clic gauche en zone de bord n'est pas transmis à Slate. | SDL : 8 codes de redimensionnement répondus par zone ; sous Wayland aussi. | L17-2, L17-3, L17-4 |
| Double clic sur l'en-tête | Géré par le système (légende) ; en plein écran, Slate l'intercepte pour basculer. | Réduire si la préférence système « réduire au double clic » est active, sinon zoom : la préférence système est lue. | Aucun traitement lu ; dépend du gestionnaire de fenêtres. `[à vérifier : observer sur X11 et Wayland]` | L17-3, L17-4 |
| Clic droit sur l'en-tête | Menu système natif (la ligne « fermer » en est retirée pour éviter la fermeture par erreur au double clic sur l'icône). L'icône d'application se déclare « menu système » : clic = menu, double clic = fermer. | Rien d'ajouté lu. | Rien lu. | L17-2, L17-3 |
| Bords | Zone de bord = marge réglable par fenêtre ; les coins sont agrandis de 5 unités de tolérance (valeur figée) par rapport au bord réel. Bords inactifs pendant qu'un menu est ouvert, fenêtre maximisée ou plein écran. | Un bord compte comme « déplaçable » pour le système afin de laisser le redimensionnement natif. | Idem Windows pour le calcul de zone. | L17-1 |
| Fenêtre maximisée | Le système fait déborder la fenêtre hors de l'écran du double de la largeur du cadre ; l'application recalcule la zone cliente vers l'intérieur et décale ses tests de zone. | Zoom du système. | Selon le gestionnaire de fenêtres. | L17-2, L17-3 |
| Menu de l'application | Un menu Slate placé dans l'en-tête, à droite de l'icône, uniquement dans une fenêtre qui porte un onglet « majeur » et dont le gestionnaire d'onglets l'autorise. Aucune barre de menus native. | Barre de menus du système : un menu « application » (à propos, préférences, services, masquer, quitter) et un menu « fenêtre » standard créés au démarrage, plus les menus de l'éditeur convertis depuis leur description Slate. Les touches équivalentes sont celles du système. | Comme Windows : menu Slate dans l'en-tête. | L17-7 |

Remarques de lecture, en vrac :

- Le même chemin de création sert à toutes les fenêtres : une « définition » commune (type, emplacement et taille souhaités, bordure du système oui ou non, transparence, barre des tâches oui ou non, toujours au-dessus, accepte l'entrée, politique d'activation, boutons, modale, régulière, cadre de redimensionnement, taille changeant souvent, échelle gérée à la main) est remplie par Slate et interprétée par chaque plateforme. L'écart entre plateformes tient presque entièrement à cette interprétation (L17-17).
- L'alignement du titre (gauche ou centre) est une propriété de la plateforme (L17-5).
- Dans les fenêtres d'ancrage, l'en-tête n'est pas une bande séparée : la bande d'onglets est l'en-tête. La zone d'ancrage réserve dans l'une de ses piles d'onglets la place de l'icône et des boutons, décale ses barres latérales de 35 unités quand un menu est présent, et fabrique elle-même la barre de titre (L17-7, L17-9).
- Un widget peut déclarer sa zone (légende, menu système, bord) : c'est ainsi que le titre, l'icône et les zones libres de la bande d'onglets deviennent « légende ». Un widget cliquable (bouton, onglet) reste en zone cliente : le système ne le voit pas. Aucun widget ne déclare « bouton agrandir », « bouton réduire » ou « bouton fermer » : le menu d'ancrage de Windows 11 au survol du bouton agrandir n'est donc pas obtenu `[à vérifier : observer sous Windows 11]` (L17-2).
- Le menu de l'application sous macOS est reconstruit à partir de la description Slate ; l'état de chaque ligne (titre, touche, coche, activé) est un cache mis à jour côté jeu, jamais quand le viewport de jeu a le focus, et seulement si une fenêtre régulière est visible (L17-7).
- Taille minimale de la fenêtre principale : 900 sur 640 (figée). Taille et position par défaut des fenêtres de réglages : 65 % de la zone de travail de l'écran principal (L17-6).

### 17.2 Les fenêtres secondaires

**Réglages du projet, préférences de l'éditeur, gestionnaire de modules.** Ce sont des onglets de rôle « nomade » (déposables dans n'importe quelle fenêtre) enregistrés auprès du gestionnaire d'onglets global ; l'éditeur et le projet les ouvrent par la même demande (« invoquer l'onglet »). La disposition par défaut les place, fermés, dans une zone à part ; à la première ouverture, la zone s'ouvre dans sa propre fenêtre du système, de 65 % de la zone de travail principale. L'utilisateur peut tirer l'onglet dans la fenêtre principale (il s'y ancre) ou le détacher à nouveau. Une seule instance par type d'onglet : redemander ramène l'onglet vivant au premier plan en attirant l'attention (L17-6, L17-8, L17-9). Sous macOS, « préférences » du menu de l'application ouvre ce même onglet sur la catégorie d'apparence (L17-7).

**Fenêtres flottantes et onglet détaché.** Tirer un onglet hors d'une bande crée une fenêtre-fantôme (type « décor de curseur » : sans entrée, toujours au-dessus, transparente à 45 %, taille bornée à 800 unités) qui suit le curseur ; ce n'est pas un glisser-déposer du système mais une opération simulée par Slate (voir 17.6). Au lâcher : sur une cible d'ancrage (bande d'onglets ou croix de cibles), l'onglet est redocké et le fantôme disparaît ; sur rien, une vraie fenêtre du système est créée à la position du fantôme, sans barre native, de taille déduite du contenu plus l'en-tête. Elle est enfant natif de la fenêtre racine pour les onglets majeurs et nomades, ou de la fenêtre du gestionnaire d'onglets pour les autres. Quand la dernière pile d'une zone se vide, la fenêtre est détruite ; pendant un glisser-déposer elle est seulement masquée, car certaines plateformes ne supportent pas la destruction en cours de glisser (L17-9).

**En-tête des fenêtres secondaires.** Le même mécanisme que la fenêtre principale (bande d'onglets comme en-tête, boutons Slate sur Windows et Linux, boutons du système sur macOS). Les fenêtres de dialogue et de sélecteur de couleur ont l'en-tête Slate simple (titre et boutons), sans min ni max (L17-1, L17-11, L17-16).

**Lien avec la fenêtre principale.**

| | Windows | macOS | Linux |
|---|---|---|---|
| Parenté | Propriétaire du système : la fille reste au-dessus de la mère et la suit à la réduction. Le style « fenêtre d'application » est cependant demandé pour toute fenêtre régulière, ce qui donne normalement un bouton dans la barre des tâches, alors qu'un commentaire du gestionnaire d'onglets affirme que les fenêtres filles n'y apparaissent pas `[à vérifier par observation]`. | Aucun lien parent-enfant du système n'est créé dans le code lu ; l'ordre repose sur les niveaux de fenêtre (normal, flottant pour une modale). Les fenêtres régulières sont inscrites au menu « Fenêtre » du système. `[à vérifier : ordre des fenêtres filles, réduction avec la mère]` | Parent SDL pour les dialogues modaux et les fenêtres « utilitaires », mais le type de chaque fenêtre est déduit d'une combinaison de drapeaux de sa définition (voir EDT-F26). Sous Wayland pur, un niveau supérieur ne se positionne pas : tout niveau supérieur est ramené à la position (0, 0). |
| Barre des tâches | Fenêtre régulière : oui (demandé). Menus, bulles, notifications, fantômes : non. | Fenêtre régulière : Dock via le menu Fenêtre. Autres : ni inscrites ni cyclables. | Non pour les utilitaires, menus, bulles, notifications. |
| Toujours au-dessus | Seulement bulles et fantômes. | Niveaux : menu = statut, bulle = menu surgissant, notification = panneau modal, fantôme = barre de menus. | Drapeau « toujours au-dessus » pour bulles et fantômes. |

**Ce qui est gardé d'une session à l'autre.** La disposition entière (zones, piles, onglets, fenêtres, séparateurs) est enregistrée dans un fichier de configuration d'utilisateur sous un nom de disposition versionné (un changement de version abandonne les anciennes avec un message). Pour chaque fenêtre : position, taille cliente (hors bordure, divisée par l'échelle de l'écran du coin haut gauche, donc indépendante de l'échelle), indicateur maximisé (la taille non maximisée est alors retenue). L'écran n'est pas mémorisé, seulement les coordonnées. À la restauration, un coin hors de l'étendue virtuelle des écrans ramène la fenêtre dans la zone de travail préférée. Enregistrement : cinq secondes (valeur figée) après la dernière ouverture, fermeture, relocalisation d'onglet ou glissement de séparateur, replanifié à chaque nouvelle demande, et à la fermeture du gestionnaire. Un simple déplacement ou redimensionnement de fenêtre ne déclenche aucun enregistrement. L'utilisateur peut nommer et recharger des dispositions (L17-9, L17-10).

### 17.3 Dialogues et alertes

- **Dans l'éditeur, une boîte de message, de confirmation ou de choix est une fenêtre Slate**, pas l'alerte du système : un point d'entrée unique, branché par l'éditeur au démarrage, remplace l'alerte de la plateforme. La fenêtre a son titre, une taille automatique, ni réduire ni agrandir, et s'ouvre au centre de la zone de travail préférée (L17-11).
- **Modale = boucle imbriquée sur le thread de jeu.** À l'ouverture, la fenêtre est empilée, les bulles sont fermées, toute capture de souris est relâchée, le mode souris précise est coupé, la fenêtre est parentée à la fenêtre régulière active (sinon à la principale). Puis le moteur n'est plus tické : une boucle de Slate (au plus 60 passes par seconde, valeur figée) pompe le système, tique et dessine l'interface jusqu'à la fermeture de la modale en tête. Les autres fenêtres ne sont pas désactivées au niveau du système : Slate jette leur entrée ; au test de zone elles répondent « zone cliente » pour qu'on voie le retour visuel d'un clic sur une fenêtre non modale. Seules la modale en tête et ses descendantes reçoivent l'entrée. Une variante pour les tâches lentes rend la boucle à l'appelant (L17-11).
- **Alerte du système, réservée aux moments où l'éditeur n'a pas encore branché ses boîtes** : avant le démarrage de l'interface, dans les outils en ligne de commande, sur erreur fatale. Windows : boîte de message système. macOS : alerte du système (les libellés de boutons « OK », « Yes », « No » sont en anglais, écrits en dur). Linux : boîte de message SDL. En mode sans surveillance, aucune boîte : la valeur par défaut est renvoyée et un message est journalisé (L17-11).
- **Ouvrir, enregistrer, choisir un dossier.** Windows : boîtes communes du système (composants COM), exécutées en mode « modal système » (toutes les fenêtres désactivées au niveau du système, menus et bulles fermés avant). macOS : panneaux d'ouverture et d'enregistrement du système exécutés de façon modale sur le fil principal de l'application (capture souris relâchée avant, modificateurs de clavier réinitialisés après). **Linux : boîtes dessinées par Slate** (un module à part, avec aussi un choix de police maison) : il n'y a pas de boîte système. La fenêtre parente du système est trouvée à partir du widget appelant (L17-12).

### 17.4 Ce qui s'ouvre par-dessus le contenu

**La règle qui choisit entre « fenêtre neuve » et « couche de la fenêtre courante ».** Il n'existe pas de réglage global. Tout menu (déroulant d'une barre, menu du clic droit, sous-menu, liste d'un champ à choix, saisie à complétion) passe par une même pile de menus. À l'ouverture d'un menu racine, la pile détermine la méthode en interrogeant les widgets du chemin, du plus proche de l'ancre vers la racine ; le premier qui répond décide ; sans réponse, le défaut est « fenêtre neuve ». Un appelant peut aussi imposer la méthode. Les sous-menus gardent celle du menu racine ; les menus « hébergés » (qu'un widget hôte dessine lui-même) sont toujours dans la fenêtre courante. Dans le code lu, deux sortes de widgets répondent toujours « fenêtre courante » : un viewport de jeu (avec en plus « ne pas passer en mode réactif ») et une fenêtre « virtuelle » (rendue hors écran, par exemple dans le monde) ; un navigateur web intégré répond selon une option de son appelant, sinon ne dit rien. Conséquence : dans l'éditeur, un menu ouvert depuis le cadre de l'éditeur est une fenêtre du système, un menu ouvert depuis un viewport de jeu en plein écran est dessiné dans la fenêtre. Un clic droit dans un viewport d'édition utilise le défaut (fenêtre neuve), car le client de vue d'édition n'en dit rien (L17-13).

| Surface | Fenêtre du système ou couche | Détails constatés | Source |
|---|---|---|---|
| Menu déroulant, menu du clic droit, sous-menu, liste d'un champ à choix | Fenêtre du système par défaut ; couche de la fenêtre hôte dans les cas ci-dessus | Fenêtre de type « menu », surgissante (pas de barre des tâches), taille automatique calculée avant création, enfant natif de la fenêtre hôte ou du menu parent, hauteur bornée à 80 % de la zone de travail ou de la fenêtre hôte (figé), largeur minimale égale à l'ancre pour une liste à choix. Fondu et glissement existent dans le code mais les animations de menu sont éteintes à la construction et ne jouent qu'au-dessus de 35 images par seconde (réglage de console). Le menu du système n'est pas utilisé pour le menu contextuel. | L17-13, L17-14 |
| Bulle d'aide | Fenêtre du système, une seule réutilisée (une par fenêtre propriétaire sous Linux) | Type « bulle », surgissante, toujours au-dessus, jamais activée, n'accepte pas l'entrée sauf bulle interactive ; délai d'apparition 0,15 s, fondu 0,1 s (réglages de console, défauts du code) ; la fenêtre est déplacée à chaque image pour suivre le curseur et évite de le recouvrir (décalage figé 16 sur 12). Un widget peut présenter lui-même la bulle (en jeu : dans la fenêtre). | L17-15 |
| Sélecteur de couleur | Fenêtre ordinaire du système, non modale par défaut | Fenêtre Slate titrée « Color Picker », sans min ni max, taille automatique, posée près du curseur dans la zone de travail (estimation de taille avant création), enfant natif de la fenêtre du widget appelant. Variantes : modale, ou ouverte « comme menu » par la pile de menus. Le sélecteur de couleur du système n'est pas utilisé. Absent sur console. | L17-16 |
| Palette de recherche ou de commandes | Aucune trouvée | Recherche par noms dans les modules de l'éditeur : aucun résultat ; la saisie à complétion passe par la pile de menus. `[à vérifier : plugins]` | L17-16 |
| Notification | Fenêtre du système, une par notification (voir 17.5) | | L17-18 |
| Fantôme de glisser d'onglet | Fenêtre du système sans entrée (voir 17.2) | | L17-9 |

**Ne pas prendre le focus du clavier.** Chaque fenêtre porte une politique d'activation (jamais, toujours, première fois) et un drapeau « accepte l'entrée ». Windows : affichage sans activation ; la fenêtre de bulle ou de fantôme est aussi transparente à la souris ; les menus et notifications sont affichés sans activation quand la politique est « jamais ». macOS : une fenêtre non régulière est sans bordure et ne peut jamais devenir fenêtre clé (le focus clavier reste donc géré par Slate, et l'activation du système n'est signalée qu'à la main pour les fenêtres qui l'acceptent). Linux : bulles non « focusables », types de fenêtre explicites (utilitaire, dialogue, glisser-déposer). Le menu, lui, prend l'activation seulement si son ouverture demande le focus immédiat (le cas d'un menu ouvert au clic) ; sinon jamais (L17-13, L17-17). `[à vérifier : routage du clavier vers un menu sur macOS]`

**Fermeture.** Échap ferme toute la pile. Une autre fenêtre activée (hors piles de menus) la ferme. Le focus Slate qui sort des menus la ferme (chemin de secours : sous macOS, les messages d'activation de fenêtre peuvent ne pas arriver). L'application qui perd l'activation ferme menus et bulles. Un clic dans la zone non cliente (en-tête) ferme les menus. L'ouverture d'une boîte du système les ferme. La destruction de la fenêtre hôte vide la pile. Aucune capture « clic dehors » séparée : c'est la perte d'activation ou de focus qui fait le travail (L17-13).

**Placement.** L'ancre est le rectangle du contrôle (ou le point du clic). Le point d'extension de la plateforme pour calculer la position existe mais n'est surchargé nulle part. Sinon : zone de travail du moniteur qui contient le coin haut gauche de l'ancre ; position par défaut sous l'ancre (menu vertical) ou à droite (sous-menu) ; si cela déborde, le menu bascule du côté qui tient (au-dessus, à gauche) ; puis décalage pour rester entièrement dans la zone de travail ; taille d'un surgissant bornée à celle de l'écran principal. Une bulle évite en plus le curseur. Sous Wayland et X11, les coordonnées d'un surgissant sont converties en coordonnées relatives à son parent (L17-4, L17-14).

### 17.5 Les notifications

- **Les avis de l'éditeur sont des fenêtres du système, pas des couches dessinées, et pas des notifications du système.** Une fenêtre par avis : type « notification », surgissante, taille automatique, transparence par fenêtre pour le fondu, jamais activée. Une tentative de ne faire qu'une fenêtre pour tous les avis est restée désactivée dans le code avec la mention que la transparence par pixel est cassée (L17-18).
- **Placement.** Pile verticale depuis le coin bas droit de la zone de travail de la fenêtre qui les demande (ou, sous Wayland, de la fenêtre parente), décalée de 15 sur 20 unités (figé), remontée au-dessus de la barre d'état ; un avis hors zone est masqué. Un avis n'est enfant de la fenêtre demandeuse que si celle-ci est visible, non réduite et possède une poignée valide ; sinon c'est une fenêtre indépendante. À chaque activation de fenêtre, les avis sont remis devant sauf si une modale est ouverte. Les avis demandés depuis un autre fil passent par une file. Un réglage de console les coupe tous ; fondu d'entrée 0,5 s, de sortie 2 s, durée de vie 1 s par défaut (L17-18).
- **Emploi des notifications du système.** Aucune API de notification du système (centre de notifications, toasts, notifications de bureau Linux) n'a été trouvée dans les modules de bureau lus ; le seul emploi de plateforme est un module de notifications locales pour iOS. Le seul signal vers le système est le clignotement de la barre des tâches de Windows jusqu'à activation, demandé par quelques outils seulement (fin d'une tâche longue de fabrication de paquets, boîte des paquets, séquenceur) ; l'implémentation de base, utilisée sur macOS et Linux, ne fait rien `[à vérifier : rebond du Dock sur macOS]`. Pour attirer l'œil sur une fenêtre déjà ouverte (une modale attend, une fenêtre de projet est redemandée), l'éditeur fait seulement clignoter son propre en-tête dessiné, pas le système (L17-18).

### 17.6 Le glisser-déposer

- **Entre fenêtres de l'éditeur : simulé.** Tout glisser interne (onglet, asset, nœud) est une opération Slate : le système voit des mouvements de souris bouton enfoncé ; la fenêtre-fantôme et le curseur sont dessinés par l'éditeur, qui décide seul de la cible. Il n'y a donc pas de retour du système (curseur, animation) pendant ces glissers (L17-9, L17-19).
- **Depuis le bureau vers l'éditeur : par le système, puis converti.** Windows : le système de dépôt OLE, une cible enregistrée par fenêtre régulière ; événements différés vers le fil de jeu (le curseur d'effet n'est alors plus modifiable). macOS : types « fichier » et « texte » du presse-papiers de glisser. Linux : événements SDL de début, fichier, texte, fin ; le dépôt est reçu en bloc à la fin, sans survol préalable. Dans les trois cas, l'opération externe devient une opération Slate (faux événement de souris) qui suit le chemin d'un glisser interne (L17-19).
- **Depuis l'éditeur vers l'extérieur : non trouvé.** Aucun appel de source de glisser du système n'a été trouvé dans l'exécutable, l'éditeur ou les outils de développement : un asset ou un fichier ne se glisse pas de l'éditeur vers le bureau ou un autre programme `[à vérifier : plugins]` (L17-19).

### 17.7 Barres de défilement, police, presse-papiers

- **Barres de défilement : celles de l'éditeur.** Widgets Slate, jamais les barres du système. Sous macOS, le delta de molette précis et le sens « naturel » sont transmis. Aucune lecture des réglages système de vitesse de molette trouvée `[à vérifier]` (L17-20).
- **Police : celle de l'éditeur.** Polices embarquées (famille sans empattement, variantes normale, italique, grasse, grasse condensée) rastérisées par un moteur de rendu de polices maison au-dessus d'une bibliothèque tierce, avec une voie à champ de distance. Aucune police du système pour l'interface `[à vérifier : polices de repli par langue]`. Un sélecteur de police du système existe (boîte commune sous Windows, panneau de polices sous macOS, boîte Slate sous Linux) mais sert à l'import d'une police, pas à l'interface (L17-12, L17-20).
- **Presse-papiers : celui du système.** Windows : API du presse-papiers, avec des échecs d'ouverture connus (le code coupe des optimisations autour) et un écouteur de changement enregistré par fenêtre ; macOS : presse-papiers du système ; Linux : SDL, où un échec de collage est une erreur fatale. Seul le texte est constaté `[à vérifier : autres formats]` (L17-20).
- **Curseur, méthode de saisie, accessibilité :** curseurs du système sur chaque plateforme ; système de méthode de saisie (IME) par plateforme ; fournisseurs d'accessibilité présents pour Windows et macOS. Non lus en détail (L17-20).

### 17.8 Plusieurs écrans et échelle d'affichage

| Point | Windows | macOS | Linux |
|---|---|---|---|
| Échelle | Processus rendu « conscient du DPI par moniteur » au démarrage si l'option est active ; échelle lue au moniteur le plus proche du point demandé. | Facteur d'échelle de l'écran trouvé à partir de la position. | Échelle de contenu de l'écran du point, arrondie au demi-pas (1,25 donne 1,5). |
| Fenêtre créée | Échelle au coin haut gauche. Une fenêtre a une seule échelle à un instant donné. | Idem, au point demandé. | Au centre de la fenêtre. |
| Fenêtre déplacée vers un autre écran | Le système signale le changement ; l'échelle de la fenêtre change, la mise en page est refaite ; pendant un déplacement, le rectangle est ajusté ; option pour gérer soi-même les changements. | Le facteur d'échelle en cache de la fenêtre est celui de l'écran où elle se trouve ; notification de changement d'écran traitée. | Recalcul au changement d'écran `[à vérifier : événement exact]`. |
| Fenêtre à cheval sur deux écrans d'échelles différentes | Une seule échelle pour toute la fenêtre ; l'autre moitié est mise à l'échelle par le système. `[à vérifier : observer]` | Le système compose chaque moitié selon son écran. `[à vérifier : observer]` | Un commentaire du code dit que le recadrage de SDL choisit le mauvais moniteur quand un niveau supérieur chevauche deux écrans : c'est donc Slate qui décide. |
| Surgissant à cheval | La zone de travail est celle du moniteur du coin haut gauche de l'ancre ; la taille d'un surgissant est déjà exprimée en pixels du bureau (la mise à l'échelle initiale est désactivée) ; le surgissant ne dépasse pas la zone de travail de cet écran. | Idem. | Idem ; coordonnées parent-relatives. |
| Notifications | Placées dans la zone de travail de la fenêtre demandeuse ; régions recalculées à chaque image si la configuration des écrans change. | Idem ; sur macOS la taille est recalculée avant déplacement pour éviter que le système croie à un changement d'écran. | Idem ; sous Wayland, ancrées à la fenêtre parente. |

La « zone de travail préférée » (utilisée pour centrer les dialogues et replacer une fenêtre hors écran) est choisie dans l'ordre : écran de la fenêtre qui a le focus clavier, écran du curseur s'il y a une fenêtre dessus, écran de la fenêtre de haut niveau active, écran de la modale active, écran principal (L17-14, L17-21).

### 17.9 Invariants, cas limites, défauts, exigences et questions de la section 17

**Invariants**

- INV-12 : toute fenêtre de bureau de l'éditeur est une fenêtre du système sans bandeau de titre natif, avec en-tête dessiné par Slate ; le choix inverse n'est fait par aucune fenêtre lue.
- INV-13 : une seule pile de menus est ouverte à la fois ; ses sous-menus gardent la méthode (fenêtre ou couche) du menu racine.
- INV-14 : tant qu'une modale est ouverte, seule la modale en tête et ses descendantes reçoivent l'entrée ; les autres fenêtres répondent « zone cliente ».
- INV-15 : l'ouverture d'un menu ferme les bulles ; l'ouverture d'une boîte du système ou d'une modale ferme menus et bulles.
- INV-16 : menus, bulles, notifications et fantômes ne sont jamais « fenêtres régulières » : ni barre des tâches, ni redimensionnement par l'utilisateur, ni compte pour la fermeture de l'application ; l'application se termine quand plus aucune fenêtre régulière n'existe.

**Cas limites et pièges**

- CL-15 : un menu est ouvert pendant un redimensionnement : les bords sont désactivés tant qu'un menu est ouvert (cohérent avec le système, évite des plantages dans des widgets coupés par le redimensionnement).
- CL-16 : l'application perd l'activation avec des menus ouverts : menus et bulles sont fermés ; sur macOS les messages d'activation de fenêtre peuvent manquer, d'où un chemin de secours par le focus Slate.
- CL-17 : fenêtre maximisée sous Windows : le cadre épais déborde de l'écran ; zone cliente, région de découpe et tests de zone sont décalés à la main, sinon le contenu dessine sur l'écran voisin et le test de zone décale de 8 pixels. Piège de maintenance.
- CL-18 : dernière pile d'une zone vidée pendant un glisser d'onglet : la fenêtre n'est que masquée jusqu'à la fin du glisser.
- CL-19 : position enregistrée hors de l'étendue des écrans (écran débranché) : la fenêtre revient dans la zone de travail préférée ; une taille plus grande que la zone est bornée.
- CL-20 : sous Wayland, la position des fenêtres de niveau supérieur ne dépend pas de l'application ; les fenêtres flottantes sont toutes à (0, 0) et la disposition enregistrée n'y est pas applicable.
- CL-21 : une notification dont la fenêtre demandeuse est réduite ou sans poignée (changement de projet) devient une fenêtre indépendante, sinon elle ne serait pas peinte.
- CL-22 : boîte de fichiers du système ouverte sur macOS : la capture de souris est relâchée avant et les modificateurs de clavier sont réinitialisés après.
- CL-23 : dépôt de fichiers depuis le bureau sous Linux : pas de survol, le dépôt arrive d'un coup ; sous Windows l'effet du curseur n'est plus réglable car le dépôt est différé.
- CL-24 : un menu ouvert depuis un viewport de jeu (y compris pendant le Play dans l'éditeur) peut être une couche de la fenêtre au lieu d'une fenêtre du système, selon le widget d'où il part.

**Défauts identifiés**

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|---|---|---|---|:---:|:---:|
| EDT-F18 | L'en-tête, les boutons de fenêtre et le menu sont redessinés par l'éditeur sur Windows et Linux alors que le système les offre | Cadre non client coupé, zones répondues au système message par message, correction manuelle du débordement maximisé, aucune zone de bouton, menu Slate dans l'en-tête | Beaucoup de code de contournement par plateforme ; fonctions du système perdues ou non vérifiées (menu d'ancrage de Windows 11, accessibilité des boutons, menu natif) ; comportement différent sur macOS | hors liste | haute |
| EDT-F19 | Trois façons de déplacer et de menu selon le système, sans raison pour l'utilisateur | Windows et Linux : le système interroge l'application à chaque test de zone ; macOS : l'application règle « déplaçable » à chaque mouvement de souris, avant le clic ; menu natif sur macOS seulement | Un déplacement macOS qui n'est précédé d'aucun mouvement (écran tactile, automatisation) peut échouer `[à vérifier]` ; expérience différente de l'en-tête et du menu | hors liste | moyenne |
| EDT-F20 | Attente de synchronisation verticale dans le gestionnaire de messages du système pendant un redimensionnement | Chaque pas de redimensionnement dort jusqu'à une période de rafraîchissement avant de rendre la main au système | Latence de redimensionnement, thread des messages bloqué | D15 | moyenne |
| EDT-F21 | Une fenêtre du système (surface, chaîne d'échange) est créée à chaque ouverture de menu, de sous-menu, de liste ou de notification ; seule la bulle est réutilisée | Pile de menus qui crée une fenêtre par niveau ; appels synchrones vers le fil principal du système sous macOS ; commentaires du code Linux sur des pertes de périphérique sur des surfaces de taille nulle | Coût de création à chaque ouverture, risques de plantage de pilote ; fermeture d'un menu = destruction | D16 | moyenne |
| EDT-F22 | Avis sans lien avec le système | Une fenêtre par avis, transparence par pixel abandonnée, aucune API de notification de bureau, clignotement de la barre des tâches sous Windows seulement | L'utilisateur qui est dans une autre application ne voit rien (sauf Windows) ; pile d'avis liée à l'écran de la fenêtre | hors liste | moyenne |
| EDT-F23 | Les boîtes de fichiers diffèrent selon la plateforme | Système sur Windows et macOS, réimplémentation Slate sur Linux | Fonctions inégales (favoris, volumes, aperçus, portails de bac à sable) ; dette de maintenance | hors liste | moyenne |
| EDT-F24 | La modale arrête le moteur et sert l'interface par une boucle imbriquée | Boucle de Slate à 60 passes par seconde (figé) sur le fil de jeu ; entrée des autres fenêtres jetée par Slate au lieu d'être désactivée par le système | Gel du monde pendant toute boîte ; ré-entrance (voir CL-10) ; fenêtres non modales qui répondent « zone cliente » plutôt que d'être grisées | D2 | haute |
| EDT-F25 | La position des fenêtres n'est enregistrée que sur événement d'onglet ou de séparateur, après 5 s figées | Aucun enregistrement sur déplacement ou redimensionnement d'une fenêtre ; écran non mémorisé | Position perdue après un plantage ou un arrêt brutal ; une fenêtre déplacée sans toucher aux onglets n'est pas retenue ; mauvais écran si la configuration change | hors liste | moyenne |
| EDT-F26 | Le type de fenêtre sous Linux est déduit d'une combinaison de drapeaux | Une longue chaîne de conditions sur la définition (menu, notification, dialogue, utilitaire, glisser) ; un drapeau modifié change le type X11 ou Wayland | Fragile : une fenêtre changeant un attribut change de rôle auprès du gestionnaire de fenêtres | hors liste | moyenne |
| EDT-F27 | Les fenêtres flottantes supposent un placement absolu que Wayland refuse | Position des niveaux supérieurs forcée à (0, 0), notifications parentées pour pouvoir être placées | Disposition à plusieurs fenêtres inutilisable sur Wayland pur | hors liste | moyenne |
| EDT-F28 | Nombreuses valeurs figées de comportement | 34 (en-tête), 5 (tolérance de coin), 0,8 (hauteur de menu), 5 s (enregistrement), 60 passes par seconde (modale), 15 sur 20 (avis), 16 sur 12 (bulle), 900 sur 640 (fenêtre principale), 64 sur 10 (boutons macOS), 800 (fantôme), 0,45 (opacité du fantôme) | Aucun réglage ; viole la règle n°4 | hors liste | basse |
| EDT-F29 | Échelle de Linux arrondie au demi-pas ; échelle unique par fenêtre sous Windows | Arrondi à 0,5 ; échelle lue à un point | Échelles intermédiaires fausses (1,25 devient 1,5) ; fenêtre à cheval mal rendue sur un écran | hors liste | basse |
| EDT-F30 | Libellés de l'alerte macOS non localisés | Textes de boutons écrits en dur en anglais | Alerte en anglais dans un éditeur localisé | hors liste | basse |
| EDT-F31 | Pas de glisser vers l'extérieur ; glisser interne sans retour du système | Glisser simulé ; aucune source de glisser du système | Impossible de déposer un asset dans un autre programme ; pas d'animation ni de curseur du système | hors liste | basse |
| EDT-F32 | Le défaut « fenêtre neuve » ne se règle pas | Aucun réglage ; seuls certains widgets (jeu, fenêtre virtuelle, navigateur) répondent autrement | Cas du plein écran ou de la réalité virtuelle dépend d'un widget ancêtre, non de l'utilisateur | hors liste | basse |

**Ce qu'Unreal fait bien (barre à dépasser)**

- Un seul chemin de création de fenêtre et une définition unique, interprétée par plateforme ; types explicites (normale, menu, bulle, notification, décor de curseur) et politique d'activation (jamais, toujours, première fois).
- Un système de zones : n'importe quel widget peut déclarer « légende », « menu système » ou « bord », et le système l'apprend par la réponse au test de zone ; le double clic de macOS respecte la préférence de l'utilisateur ; le menu système de Windows est conservé.
- Le glisser d'onglet avec fantôme, cibles d'ancrage, détachement en vraie fenêtre, retour par dépôt, et dispositions nommées.
- Une pile de menus unique avec méthode (fenêtre ou couche) décidée par le contexte, qui évite d'ouvrir des fenêtres du système dans un jeu en plein écran.
- Placement des surgissants dans la zone de travail de l'écran de l'ancre avec bascule de côté, bulles qui évitent le curseur, notifications empilées et remises devant.
- Modale qui garde l'interface vivante et donne un retour visuel au clic sur une autre fenêtre ; boîtes de fichiers du système sur Windows et macOS.

**Exigences pour le design** (à la suite de EX-14 ; chaque exigence s'ajoute à DEC-275 et ne le remplace pas)

- EX-15 : chaque fenêtre de l'éditeur a un en-tête, des boutons de fenêtre et un comportement de déplacement, de redimensionnement, de double clic, de clic droit et de bords qui soient ceux du système et identiques d'une fenêtre à l'autre sur une même plateforme ; ce que le système sait faire n'est pas redessiné sans raison écrite.
- EX-16 : le système apprend la zone sous le pointeur d'un en-tête dessiné par l'application de façon à conserver le déplacement, le redimensionnement, le double clic, le menu système, l'ancrage de bord et, là où il existe, l'ancrage au survol du bouton agrandir.
- EX-17 : le menu de l'application est celui du système sur chaque plateforme (DEC-272) ; la spec constate qu'Unreal ne le fait que sous macOS.
- EX-18 : tout ce qui s'ouvre par-dessus le contenu a une règle explicite et réglable pour choisir fenêtre du système ou couche, avec un cas défini pour un jeu en plein écran et pour la réalité virtuelle ; la règle ne dépend pas d'un widget ancêtre implicite.
- EX-19 : une fenêtre ouverte par-dessus le contenu ne prend pas le focus du clavier sauf demande ; elle se ferme sur Échap, perte de focus, perte d'activation de l'application et ouverture d'une boîte du système ; elle est placée dans la zone de travail de l'écran de l'ancre, bascule de côté si besoin, et ne dépasse pas cet écran.
- EX-20 : les alertes, boîtes d'ouverture et d'enregistrement et les notifications utilisent le système sur chaque plateforme où il les offre, avec un repli défini là où il manque (sur Linux, le portail de bureau ou une boîte à nous) ; une notification de l'éditeur ne dépend pas de la visibilité de la fenêtre demandeuse (DEC-275).
- EX-21 : une modale n'arrête ni le moteur ni le rendu des autres fenêtres ; les fenêtres qu'elle bloque le montrent comme le fait le système.
- EX-22 : la position, la taille, l'état maximisé et l'écran de chaque fenêtre sont enregistrés à chaque changement (avec une temporisation réglable) et restaurés sur un écran valide ; la restauration gère un écran débranché et une échelle différente.
- EX-23 : l'échelle d'une fenêtre suit son écran à chaque changement, et la règle pour une fenêtre à cheval est écrite ; un surgissant tient compte de l'échelle de l'écran où il s'ouvre.
- EX-24 : toutes les valeurs de cette section (hauteur d'en-tête, tolérance de bord, hauteur maximale de menu, délais, décalages, tailles minimales, temporisation d'enregistrement) sont des réglages avec défaut (règle n°4).
- EX-25 : le comportement de fenêtre est pilotable par commande : ouvrir, fermer, placer, lister les fenêtres et leurs états, ouvrir un réglage (règle n°3).
- EX-26 : l'éditeur fonctionne sous Wayland sans placement absolu de fenêtres de niveau supérieur, ou le dit.

**Questions pour le design** (à la suite de Q-15)

- Q-16 : comment obtenir sur Windows, macOS et Linux, avec un en-tête dessiné par nous, le déplacement, le double clic, le clic droit, l'ancrage de bord, le plein écran natif et l'accessibilité des boutons que le système offre ? Qu'est-ce qui n'est pas atteignable sur chaque système ?
- Q-17 : comment fournir un menu natif sur Windows et Linux quand l'en-tête est dessiné ? Unreal ne le fait pas : que perd-on si l'on suit son exemple ?
- Q-18 : quel coût de création d'une fenêtre du système (surface, chaîne d'échange, ressources de rendu) par ouverture de menu ou de bulle est acceptable, et que garde-t-on d'une ouverture à l'autre ?
- Q-19 : quelle règle sépare la fenêtre du système et la couche dans un jeu en plein écran exclusif, sur un écran unique et en réalité virtuelle ? Qui la fixe (le jeu, l'éditeur, l'utilisateur) ?
- Q-20 : comment rendre une modale sans arrêter le moteur, et quelles fenêtres reste-t-il utilisables pendant qu'elle est ouverte ?
- Q-21 : comment placer et mémoriser des fenêtres flottantes sous Wayland ?
- Q-22 : comment mémoriser un écran de façon stable (identité, pas coordonnées) pour que la disposition revienne sur le bon écran ?
- Q-23 : comment fournir les notifications du système sur chaque plateforme, avec quel repli, et que reste-t-il de la pile d'avis dessinés par l'éditeur ?
- Q-24 : veut-on le glisser vers l'extérieur (un asset vers le bureau) ? Quel retour le système doit-il donner pendant un glisser interne ?
- Q-25 : quelle échelle pour une fenêtre à cheval sur deux écrans, et comment un surgissant s'y comporte-t-il ?

**Limites propres à la section 17 (`[à vérifier]`)**

- Menu d'ancrage de Windows 11 au survol du bouton agrandir, coins arrondis et thème sombre de l'en-tête sous Windows : aucun appel trouvé, à observer.
- Double clic et clic droit sur l'en-tête sous Linux (X11 et Wayland) ; ordre des fenêtres filles sous macOS ; présence du bouton de barre des tâches des fenêtres filles sous Windows (code et commentaire se contredisent) ; rebond du Dock macOS.
- Routage du clavier vers un menu sous macOS (les fenêtres sans bordure ne deviennent pas fenêtre clé).
- Palettes de commandes et surfaces de recherche : plugins non lus ; glisser vers l'extérieur : plugins non lus.
- Polices de repli par langue, réglages système de vitesse de molette, autres formats du presse-papiers.
- Comportement visuel d'une fenêtre à cheval sur deux écrans d'échelles différentes : à observer.
- Entrée de texte (IME) et accessibilité des fenêtres : modules présents, non lus.
- Rien de cette section n'a été observé en lançant Unreal : tout est lecture du source.

### 17.10 Actions et états pilotables liés aux fenêtres

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|---|---|---|:---:|---|
| Ouvrir les réglages du projet, les préférences, le gestionnaire de modules | action | menus, menu de l'application sous macOS, code (ouvrir l'onglet) | non | pas de commande ; l'ouverture d'onglet est une demande de code |
| Sauvegarder, charger, nommer une disposition de fenêtres | action | menu « fenêtre » de l'éditeur, code | non | disposition dans un fichier de configuration d'utilisateur |
| Détacher, ancrer, fermer un onglet ou une fenêtre | action | glisser à la souris, menus d'onglet | non | aucune commande par nom |
| Placer, redimensionner, agrandir une fenêtre | action | souris, boutons de fenêtre, code | non | aucune commande ; lecture des fenêtres seulement par code |
| Lister les fenêtres et leur état | lecture | code, débogueur d'interface | non | |
| Désactiver les avis de l'éditeur | réglage | variable de console | oui | seul réglage lu sur les avis ; durées par avis dans le code d'appel |
| Délai et fondu des bulles, cadence minimale pour animer les menus | réglage | variables de console | oui | défauts du code |
| Échelle d'affichage de l'interface | réglage | préférences, configuration | partiel | mode sans surveillance : option de configuration pour la conscience DPI sous Windows |
| Désigner où s'ouvre un menu (fenêtre ou couche) | réglage | code (méthode passée à l'ouverture) | non | aucun réglage utilisateur |

Trous à ne pas reproduire : aucune commande pour agir sur une fenêtre, aucune lecture de la liste des fenêtres, aucune valeur de comportement d'en-tête, de menu ou d'avis en réglage.

### 17.11 Où se rangent les outils de débogage et d'essai, et quand un réglage changé prend effet (lu le 2026-12-03)

Lu dans le source pour le calibreur de mires (`docs/design/mires.md`, amendement 1), par DEC-277 ; rien n'a été observé en lançant Unreal.

- **Le menu.** Les outils de développement de l'éditeur de niveau se rangent dans le menu « Outils » : une rubrique « Instrumentation » y porte un sous-menu « Débogage », lui-même en deux groupes, « Débogage » et « Essais » (ce dernier pour les outils d'essais automatiques), puis d'autres rubriques (profilage, audit, plateformes, divers). Il n'y a pas de menu « Débogage » en tête de barre.
- **La fenêtre des réglages.** Elle n'a pas de bouton « Appliquer » : une propriété modifiée est écrite aussitôt dans le fichier de configuration de sa section ; si la propriété porte la marque « redémarrage nécessaire », la fenêtre le signale (l'application doit être relancée pour la prendre).
- **Les variables de réglage du moteur** (la console) forment un seul ensemble par processus : deux valeurs d'une même variable ne peuvent pas coexister dans un même processus.

## 18. Comportements de pièces d'interface de base

Section ajoutée le 2026-11-30, à la demande du mainteneur (DEC-277 : en cas de doute sur un comportement, on prend la logique d'Unreal, c'est-à-dire ce que la personne voit et obtient, jamais le code). Lecture étroite : sept questions posées par l'auteur des pièces d'interface de notre éditeur, rien d'autre. Source lu seulement, rien lancé. Ce n'est ni une étude ni une mesure. Les sections 4 à 16 ne sont pas modifiées. Les repères de lecture (fichiers, fonctions) sont dans la trace locale de lecture, repères L18-1 à L18-7 (un par sous-section). Corrigée le même jour après la relecture de conformité, qui a rouvert le source. Chaque phrase non établie par la lecture porte `[à vérifier]`.

### 18.1 Le champ de nombre du panneau de détails

**Ce que fait la pièce.** C'est un champ à glisser qui devient un champ de texte au clic sans glisser, ou quand il reçoit le focus par la touche de tabulation ou par le code. Tant que la personne tape, la valeur de l'objet ne change pas : seul le glissement envoie des changements intermédiaires (une seule transaction, ouverte au début du glissement, après un petit seuil de déplacement, et fermée à la fin).

**Ce qui est accepté à la frappe : seulement pour un seul objet.** Quand le champ porte la valeur d'un seul objet, chaque modification du texte (frappe ou collage) est filtrée : on garde le texte jusqu'au premier caractère refusé et on jette la suite. Sont acceptés les chiffres, les parenthèses, les signes plus, moins, égal, étoile, barre oblique, barre oblique inverse, accent circonflexe, pour-cent, le point et la virgule, plus le séparateur décimal, le séparateur de milliers et les chiffres de la région de l'éditeur. **Les lettres et les espaces sont donc refusés à la frappe** : dans ce champ, la racine carrée (qui s'écrit en lettres) et les espaces dits ignorés ne peuvent pas être tapés ; si le tout premier caractère est refusé, le champ revient à la valeur affichée. La virgule est acceptée à la frappe quelle que soit la région ; ce qu'elle devient se décide à la lecture. Le séparateur de milliers de la région est accepté à la frappe puis refusé à la lecture. **Pour une sélection de plusieurs objets aux valeurs différentes**, le champ est un champ de texte simple **sans aucun filtre** : lettres, espaces et racine y passent.

**Comment le texte est lu.** Le résultat pour la personne : le point est toujours accepté comme signe décimal ; la virgule l'est selon la région de l'éditeur ; un texte qui n'est pas un nombre est essayé comme expression ; sinon il est refusé. Un séparateur de milliers n'est jamais accepté à la saisie.

Un réglage des préférences de l'éditeur fait suivre la région (et non la langue) à la saisie des nombres : il est actif dans la configuration livrée de l'éditeur (lu) ; éteint ou absent, seul le point décimal du format neutre est reconnu. La région de l'éditeur est un réglage distinct de sa langue d'affichage `[à vérifier : sa valeur par défaut, supposée celle du système]`.

**Conséquences pour la virgule et le point.**
- Le point est **toujours accepté** comme signe décimal, quelle que soit la région, y compris dans une expression.
- La virgule est un **signe décimal si les formats régionaux de l'éditeur l'emploient** (région française, par exemple : « 1,5 » vaut un et demi), réglage actif. Un éditeur en anglais réglé sur une région française la prend ; un éditeur en français réglé sur une région anglaise ne la prend pas.
- Dans une région où la virgule sert aux milliers, elle n'est **jamais un séparateur de milliers à la saisie** : « 1,5 » n'est pas reconnu comme nombre, et l'essai d'expression ne connaît pas non plus la virgule isolée `[à vérifier : déduit du code, pas observé]`. La valeur d'avant revient alors (voir plus bas).
- Le réglage éteint : la virgule n'est jamais un signe décimal.

**Les expressions sont calculées.** Opérateurs : addition, soustraction, multiplication, division, reste (pour-cent), puissance (accent circonflexe), parenthèses, signe plus ou moins en préfixe, racine carrée en préfixe. Priorité : la puissance d'abord, puis multiplication, division et reste, puis addition et soustraction. Les espaces sont ignorés par le calculateur (mais pas tapables pour un seul objet, voir plus haut). **Un opérateur d'affectation en tête** (plus-égal, moins-égal, étoile-égal, barre-égal) prend la valeur actuelle du champ comme premier terme : « +=5 » ajoute cinq, « *=2 » double. La puissance, la racine et le reste sont calculés en simple précision : le résultat est inexact pour une propriété en double précision (EDT-F36). Le résultat est ramené aux limites du type, mais ce bornage est appliqué après la conversion vers le type, donc sans effet fiable pour un entier hors limites ; un résultat décimal donné à un champ entier est tronqué `[à vérifier : relu par la conformité, non par moi]` ; la valeur tapée est de plus bornée aux limites déclarées de la propriété. Pour une sélection de plusieurs objets aux valeurs différentes, l'expression est évaluée **pour chaque objet** avec sa propre valeur comme point de départ : le texte « plusieurs valeurs » y est remplacé par la valeur de chacun, si bien que « plusieurs valeurs + 1 » ajoute un à chaque objet `[à vérifier : la saisie elle-même n'a pas été observée]`. Une division par zéro est une erreur : retour silencieux.

**À la validation.** Entrée valide ; une perte de focus valide aussi (voir 18.5). Si le texte n'est pas un nombre ni une expression valide, pour **un seul objet**, **rien n'est envoyé** : ni modification, ni transaction, ni message d'erreur ; le champ se recharge depuis la valeur courante de l'objet, donc **la valeur d'avant revient**. Un texte vide fait de même. **En sélection multiple aux valeurs différentes, ce n'est pas le cas** : chaque objet est réévalué avec son propre texte et **les valeurs sont réécrites quand même** ; qu'une étape d'annulation en naisse n'est pas établi `[à vérifier]`. Si le nombre lu est égal à la valeur actuelle pour un seul objet, aucune modification n'est faite. Échap **dans le champ de nombre d'un seul objet**, quand le texte a changé depuis l'entrée, remet le texte d'origine sans quitter le champ ; si du texte est sélectionné, le premier Échap ôte la sélection et seul le second remet le texte. **En sélection multiple, Échap ne remet rien** (voir 18.5).

**À l'affichage.** Aucun séparateur de milliers ; le signe décimal est celui de la région quand le réglage est actif ; pour un nombre à virgule, au moins un et au plus six chiffres après le signe décimal par défaut ; pour un entier, aucun. Un champ avec unités a sa propre mise en forme `[à vérifier : non lue]`.

### 18.2 Les flèches du clavier dans la grille de vignettes du navigateur de contenu

Le navigateur de contenu utilise la grille de tuiles standard de Slate, alignée à gauche, avec ses réglages par défaut (passage à la rangée voisine activé, entrée de liste par proximité éteinte). Ce qui suit est donc le comportement de cette grille.

**Principe.** Une flèche **sélectionne** l'élément visé (la sélection suit la navigation) et le fait défiler dans la vue. Avec Maj, la sélection s'étend en plage ; avec Ctrl, elle ajoute l'élément. Une touche Alt enfoncée fait ignorer Début, Fin et les touches de page.

| Situation | Ce que fait la grille |
|---|---|
| Droite, Gauche | élément suivant ou précédent dans l'ordre de lecture ; **au bout d'une rangée on passe à la rangée voisine** (Droite sur la dernière vignette d'une rangée prend la première de la suivante) ; Gauche sur la toute première vignette et Droite sur la toute dernière : la grille ne choisit rien et rend la navigation au traitement général de l'interface (qui peut déplacer le focus hors de la grille) |
| Bas | même colonne, rangée suivante |
| Bas depuis l'avant-dernière rangée quand la dernière est plus courte et n'a pas cette colonne | prend **la dernière vignette** de la grille |
| Bas depuis la dernière rangée | la grille ne choisit rien et rend la navigation au traitement général |
| Haut | même colonne, rangée précédente |
| Haut sur la première rangée | la grille ne choisit rien et rend la navigation au traitement général de l'interface `[à vérifier : où va alors le focus]` |
| Début, Fin | première, dernière vignette de la liste |
| Page précédente, Page suivante | saut d'un nombre de vignettes égal à celui des vignettes actuellement construites, arrondi vers le bas à un nombre entier de rangées ; si le saut dépasse le début ou la fin, on prend la première ou la dernière vignette `[à vérifier : ce que vaut ce nombre, qui dépend des vignettes créées par la mise en page]` |

**Sans élément choisi.** Les flèches partent comme si l'indice courant était la première vignette pour Gauche et Droite, et un cran avant la première pour Haut et Bas. Résultat constaté par la lecture : la **première Droite choisit la deuxième vignette** ; la première Gauche et la première Haut ne choisissent rien (la grille rend alors la navigation au traitement général) ; **la première Bas choisit la dernière vignette de la première rangée**. Début, Fin et les touches de page partent de la première vignette. Cette bizarrerie (Bas sans sélection qui saute à la fin de la première rangée, Droite qui saute la première vignette) est un défaut de la pièce, pas un choix visible (EDT-F33) ; la lecture ne dit pas si le navigateur la corrige par ailleurs, par exemple en sélectionnant une vignette à l'ouverture `[à vérifier]`.

### 18.3 Les onglets qui ne tiennent pas dans leur bande

Les onglets d'une pile partagent la bande à **largeur égale** : une part égale de la bande, recouvrement entre onglets compris. Pendant un glisser d'onglet, l'onglet tiré est compté en plus. La largeur est plafonnée (valeurs figées : 160 sur 25 unités pour un onglet ordinaire, 210 sur 50 pour un onglet « majeur »), et ne descend sous aucun plancher dans le code lu : les onglets **rétrécissent sans limite**, tous toujours à l'écran. Un onglet sans nom est d'une largeur fixe (53 unités avec bouton de fermeture, 32 sans).

Par conséquent : **aucun défilement de la bande, aucun bouton de dépassement, aucun menu qui liste les onglets cachés** n'a été trouvé dans la bande ; et comme tous les onglets sont visibles, **l'onglet actif est toujours visible**. Le clic droit sur une bande ouvre un menu d'options et de fermeture (fermer cet onglet, fermer les autres, etc.), qui n'est pas une liste d'onglets. L'avant-plan d'une bande est peint par-dessus ses voisins. Ce qui reste non établi : la coupure ou les points de suspension du libellé d'un onglet très étroit `[à vérifier]` ; la taille minimale de fenêtre qui borne en pratique le rétrécissement `[à vérifier]` ; la liste de tous les onglets possibles par le menu de fenêtre de l'éditeur, qui est un menu de lancement et pas une liste des onglets d'une bande `[à vérifier : non lu]`.

Défaut : EDT-F34.

### 18.4 La capture d'un raccourci clavier dans les préférences

**Enregistrement.** On clique dans la case (elle passe en mode capture ; un texte d'aide, « taper une nouvelle combinaison » en paraphrase, apparaît, ou la combinaison par défaut de la commande si elle en a une) puis on **tape la combinaison** elle-même : chaque appui de touche est lu avec les modificateurs enfoncés à cet instant ; il n'y a pas de bouton « enregistrer ». La **première touche qui n'est pas un modificateur** valide la combinaison tout de suite (si elle n'est pas en conflit) : elle est enregistrée, la capture s'arrête et le focus clavier est rendu. Appuyer seulement sur Maj, Ctrl, Alt ou Cmd ne valide rien : la case montre les modificateurs enfoncés.

**Affichage.** Sous Windows et Linux, les modificateurs dans l'ordre Ctrl, Cmd, Alt, Maj, puis la touche, séparés par un signe plus : **« Shift+G »** dans la langue anglaise (le mot « Maj » dépend de la traduction de l'éditeur). **Sous macOS, l'ordre affiché est Cmd, Ctrl, Option, Shift** : l'indicateur « contrôle » du code s'y affiche « Cmd », l'indicateur « commande » s'y affiche « Ctrl », et Alt s'y affiche « Option » (lu, pour l'affichage) `[à vérifier : quelle touche physique allume chaque indicateur sur macOS]`.

**Une touche seule sans modificateur est acceptée** (par exemple la lettre G) : pour la lecture, seule une touche qui n'est pas un modificateur est requise.

**Échap n'annule pas la capture : il est enregistré comme n'importe quelle touche** (la pièce de capture n'a aucun traitement particulier pour lui : établi pour la pièce seulement `[à vérifier : un pré-traitement d'entrée ou un parent qui prendrait Échap avant elle n'a pas été lu]`). Pour sortir sans changer, on clique ailleurs (ou on perd le focus) sans avoir tapé de touche : l'ancienne combinaison est conservée ; on peut aussi retirer une combinaison par une petite croix, visible quand la case n'est pas en capture et qu'une combinaison existe. Si une combinaison valide a été tapée sans conflit, elle est déjà enregistrée au moment de la perte de focus.

**Conflit.** La recherche parcourt **le contexte de la commande, ses contextes parents, puis ses contextes enfants**, et s'arrête à la première commande trouvée ; elle ignore la commande en cours d'édition. Si la combinaison est déjà prise : une fenêtre de mise en garde s'ouvre sous la case, en couleur d'avertissement, qui dit en anglais que la combinaison est déjà liée à telle commande (libellé affiché, vu dans le source, non observé) et propose un bouton de remplacement (libellé affiché : « Override »). La combinaison n'est **pas enregistrée tant que la personne n'a pas cliqué** ce bouton ; alors la combinaison est **retirée de l'autre commande, seulement dans l'emplacement (principal ou secondaire) qui la porte** (l'autre emplacement de cette commande reste) et donnée à celle-ci (remplacement, pas partage ; voir 18.17). Fermer la mise en garde (clic ailleurs, Échap sur la fenêtre de mise en garde) ou perdre le focus pendant un conflit **n'enregistre rien**. Une commande a **deux emplacements** de combinaison, chacun avec sa case (lu).

### 18.5 Quitter un champ en cours de saisie par un clic ailleurs

**Règle commune : quitter un champ le valide, il ne l'abandonne pas.** La perte du focus clavier d'un champ de texte déclenche toujours la validation du texte courant, au même titre qu'Entrée ; seule la raison de la validation est différente (Entrée, déplacement du focus par la souris ou par Tab, focus effacé, autre). Le champ de nombre et le champ de texte du panneau de détails **appliquent le texte sans regarder la raison** : la valeur est donc posée dans les deux cas. **Échap n'abandonne que dans un cas** : le champ de nombre d'un seul objet, où Échap remet le texte d'origine (la validation qui suit ne change plus rien ; si du texte est sélectionné, un premier Échap n'ôte que la sélection). **Dans le champ de texte du panneau de détails et dans le champ de nombre d'une sélection multiple, Échap ne remet pas le texte** : il ne fait qu'ôter une sélection de texte, et quitter le champ valide ce qui est tapé. Deux champs voisins du même panneau n'ont donc pas le même Échap (EDT-F37).

Détails :
- **Clic sur une autre ligne, un autre champ, un autre panneau, ou sur un fond ou un libellé : le champ est validé.** Après le traitement de l'appui, si personne n'a pris ni demandé le focus, l'interface le donne au **plus proche ancêtre sous le pointeur qui sait le recevoir** (la liste du panneau de détails le sait, la fenêtre elle-même aussi) : un clic sur une zone sans focus retire donc le focus du champ, qui est validé (raison : déplacement par la souris). Exceptions lues : un clic dans une bulle d'aide interactive, ou une pièce qui garde ou redirige elle-même le focus.
- **Champ de texte du panneau de détails** : même validation à la perte du focus, avec ou sans changement ; la valeur n'est modifiée (et une transaction ouverte) que si le texte est différent du texte actuel. Après Entrée, le champ garde le focus ; le texte d'un champ à une ligne est sélectionné en entier.
- **La fenêtre perd l'activation** : la fenêtre mémorise le widget qui avait le focus et **le lui redonne à la réactivation** ; la lecture ne montre pas d'effacement du focus à la désactivation, donc le champ reste en saisie sans validation tant que le focus n'est pas réellement retiré par un autre chemin `[à vérifier : si la plateforme retire le focus au système au moment de la désactivation ; à observer]`. L'activation d'une **autre** fenêtre de l'éditeur, elle, déplace le focus et valide le champ.

### 18.6 La liste déroulante déjà ouverte

- **Le bouton qui montre la valeur ouvre sur l'appui de la souris**, pas au relâchement. Un clic sur ce bouton quand la liste est ouverte **la ferme** et ne la rouvre pas, que la liste ait déjà été fermée par l'activation de la fenêtre du bouton ou qu'elle soit encore ouverte quand le bouton reçoit l'appui. **Dans ce second cas, la liste valide d'abord la ligne surlignée** : si la personne a parcouru la liste au clavier, ce clic **change la valeur**. C'est un défaut pour la personne : un clic pour refermer la liste peut changer la valeur sans qu'elle ait rien choisi à la souris (EDT-F39).
- **Un clic ailleurs ferme la liste ET agit sur ce qui est cliqué** : la liste est fermée par l'activation de la fenêtre cliquée (ou la perte de focus), pas par un traitement de la souris ; le clic lui-même n'est pas avalé (aucun code d'absorption de clic trouvé dans la pile de menus). Le premier clic ne se contente donc pas de fermer. `[à vérifier : si le système d'exploitation livre bien ce clic d'activation à l'application sur chaque plateforme ; observé nulle part ici]`.
- Échap ferme la liste sans changer la valeur ; le choix d'une ligne ferme la liste, **même si c'est la valeur déjà choisie**. La valeur n'est annoncée comme changée que si la ligne est différente de l'actuelle (sauf option contraire de l'appelant).
- **La molette au-dessus d'une liste fermée ne change pas la valeur** : la pièce n'a aucune gestion de molette. Pour un champ à choix focalisé et fermé, **les flèches Haut et Bas changent la valeur** pour la ligne précédente ou suivante, sans ouvrir la liste, et sans effet aux deux extrémités (la touche est prise dans tous les cas : elle ne déplace pas le focus). La variante du panneau de détails (liste à recherche pour les énumérations) traite aussi Haut et Bas, en sautant les valeurs interdites `[à vérifier : son chemin de validation, non relu]`. Le bouton de la liste ne prend pas la bulle d'aide quand elle est ouverte.

### 18.7 Le sélecteur de couleur

**Ouverture.** Un clic gauche sur la pastille de couleur d'une propriété ouvre le sélecteur **dans une fenêtre à part**, ordinaire, **non modale** : titre « sélecteur de couleur » (paraphrase du titre anglais affiché), avec **barre de titre dessinée comme les autres fenêtres de l'éditeur** (voir 17.1 ; `[à vérifier : pas relu pour ce sélecteur en particulier]`) mais sans boutons réduire ni agrandir, taille automatique, posée près du curseur en restant dans l'écran. Elle est enfant de la fenêtre qui contient la pastille. Une seule fenêtre de sélecteur existe à la fois : en ouvrir une seconde détruit la première (elle équivaut à un abandon si le réglage « ne valider qu'avec OK » de la première était demandé, sinon la valeur courante reste). Un clic droit n'ouvre rien. Si la propriété est en lecture seule, rien ne s'ouvre. Cas particulier : une pastille située dans un menu ouvre le sélecteur comme un menu (fenêtre de menu), non traité plus loin. Le sélecteur du système n'est pas utilisé.

**Pendant qu'elle est ouverte.** La valeur de l'objet **change en direct** à chaque modification dans le sélecteur (sans transaction par changement : une seule transaction ouverte à l'ouverture, nommée d'après la propriété), sauf si la propriété demande de ne valider qu'avec OK, ou seulement à la fin du glissement. La fenêtre **reste ouverte quand on clique ailleurs** (elle n'est ni un menu ni une modale) : on peut continuer à travailler dans l'éditeur, **tant que le panneau de détails ne se reconstruit pas** : elle se ferme quand il se reconstruit (par exemple quand la sélection change) ou quand l'objet édité est remplacé. **La transaction ouverte à l'ouverture reste ouverte tout le temps que la fenêtre l'est** ; les transactions s'imbriquent par un compteur, donc toute autre modification faite pendant ce temps est versée dans l'étape du sélecteur ; ce qu'Annuler en fait n'est pas établi `[à vérifier]` (EDT-F38).

**Fermeture, et ce que devient la valeur.**

| Façon de fermer | Valeur finale | Transaction |
|---|---|---|
| bouton OK | la valeur choisie (elle est aussi ajoutée aux couleurs récentes) | fermée : une étape d'annulation unique pour l'ensemble |
| bouton Annuler | **l'ancienne valeur** de chaque objet est remise | transaction abandonnée (aucune étape d'annulation) |
| bouton de fermeture de la fenêtre | la valeur du moment est **gardée** (sauf pour une propriété qui ne valide qu'avec OK : alors annulée comme Annuler) | fermée comme OK |
| **Échap** | **aucun traitement de la touche trouvé dans le sélecteur** : elle ne ferme pas la fenêtre `[à vérifier : par observation, car une autre couche pourrait la prendre]` | |
| clic ailleurs | rien : la fenêtre reste ouverte | |

Le sélecteur propose aussi une pipette (prélèvement d'une couleur à l'écran, pouvant être annulé), une bascule de l'espace de couleur et des listes de couleurs. Où va le **focus du clavier après la fermeture** : **non établi** par la lecture (Slate rend le focus à la fenêtre parente par son traitement général d'activation, non lu pour ce cas) `[à vérifier : observer ; ce qui reçoit le focus après OK et après Annuler]`.

### 18.8 Défauts, exigences et questions de la section 18

**Défauts**

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|---|---|---|---|:---:|:---:|
| EDT-F33 | La grille de vignettes sans sélection choisit une vignette arbitraire | Pour Gauche et Droite l'indice de départ est la première vignette, pour Haut et Bas c'est un cran avant ; le calcul de la rangée suivante en part | Première Bas : dernière vignette de la première rangée ; première Droite : deuxième vignette ; la personne ne voit pas de règle | hors liste | basse |
| EDT-F34 | Les onglets d'une bande rétrécissent sans limite et sans repli | Part égale de la bande pour chaque onglet, aucun plancher, aucun défilement, aucune liste des onglets | Beaucoup d'onglets : libellés illisibles ; l'onglet actif est toujours à l'écran mais on le repère mal parmi des onglets minuscules | hors liste | moyenne |
| EDT-F35 | Un texte invalide est écarté sans message | Le champ de nombre rejette un texte qui n'est ni un nombre ni une expression sans rien dire et recharge la valeur d'avant. *Retiré pour sa moitié « un clic sur une zone sans focus laisse le champ en saisie » : le fait était faux (conformité du 2026-11-30) ; ce clic valide le champ.* | La personne ne sait pas que sa saisie a été refusée ; elle peut croire qu'elle est prise | hors liste | basse |
| EDT-F36 | Puissance, racine et reste calculés en simple précision | L'évaluation d'expression passe par un calcul à précision réduite pour ces opérateurs | Résultat inexact pour une propriété en double précision | hors liste | basse |
| EDT-F37 | Échap n'a pas le même sens dans deux champs voisins du même panneau | Il remet le texte dans le champ de nombre d'un seul objet, mais pas dans le champ de texte ni dans le champ de nombre d'une sélection multiple (il n'ôte qu'une sélection de texte) | Une personne qui appuie sur Échap pour abandonner peut valider ce qu'elle a tapé en quittant le champ | hors liste | moyenne |
| EDT-F38 | La transaction du sélecteur de couleur reste ouverte tant que la fenêtre l'est | Les transactions s'imbriquent par un compteur : toute autre modification faite pendant ce temps est versée dans l'étape du sélecteur ; la fenêtre se ferme aussi quand le panneau de détails se reconstruit | Des modifications sans rapport se défont avec la couleur ; le sélecteur disparaît quand la sélection change | hors liste | moyenne |
| EDT-F39 | Un clic sur le bouton d'une liste encore ouverte valide la ligne surlignée | Dans ce chemin, la liste valide d'abord la ligne surlignée au clavier avant de se fermer | Un clic pour refermer peut changer la valeur sans que la personne ait choisi à la souris | hors liste | basse |
| EDT-F40 | Un texte invalide en sélection multiple aux valeurs différentes réécrit les valeurs | Chaque objet est réévalué avec son propre texte, et l'écriture est demandée même sans résultat nouveau | Une étape d'annulation ou une modification apparaît alors que la saisie est refusée `[à vérifier : étape d'annulation]` | hors liste | basse |

Raison du « hors liste » pour EDT-F33 à F40 : aucun défaut de la liste D1–D16 ne porte sur l'ergonomie d'une pièce de saisie.

**Exigences pour le design** (à la suite de EX-26 ; ce sont des demandes tirées de ce que fait Unreal, au moins aussi bien, à peser avec les règles écrites du mainteneur)

- EX-27 : un champ de nombre accepte le point comme signe décimal quelle que soit la région, et la virgule comme signe décimal quand les formats régionaux de l'éditeur l'emploient ; un séparateur de milliers n'est pas accepté à la saisie ; un texte qui n'est ni un nombre ni une expression laisse la valeur d'avant, sans modification ni transaction, aussi pour une sélection multiple (où Unreal réécrit les valeurs : EDT-F40).
- EX-28 : un champ de nombre calcule les expressions (opérateurs courants, parenthèses, puissance, racine) et les opérateurs d'affectation en tête sur la valeur actuelle, par objet pour une sélection multiple ; la personne peut taper tout ce que le calculateur sait lire (pour un seul objet, Unreal refuse les lettres et les espaces à la frappe, si bien que la racine y est inatteignable : à ne pas reproduire).
- EX-29 : quitter un champ de saisie le valide, comme Entrée ; Échap avant de quitter l'abandonne, dans tous les champs (Unreal ne le fait que pour le champ de nombre d'un seul objet : EDT-F37, ce qui est mieux à faire) ; la valeur n'est modifiée que si elle diffère.
- EX-30 : dans une grille de vignettes, les flèches sélectionnent, passent à la rangée voisine aux bouts, vont à la dernière vignette quand la rangée du dessous est plus courte, et Début, Fin et les touches de page ont les effets décrits en 18.2 ; avec aucune sélection, une règle visible et sans saut de vignette est définie (la forme est la question Q-28).
- EX-31 : une liste déroulante se ferme au clic sur son propre bouton, ne se rouvre pas au même appui, se ferme au clic ailleurs **sans** avaler ce clic ; la molette au-dessus d'une liste fermée ne change pas la valeur ; Haut et Bas sur une liste fermée focalisée la changent ; un clic pour refermer ne change pas la valeur (Unreal valide alors la ligne surlignée : EDT-F39 ; la forme à donner est la question Q-32).
- EX-32 : la capture d'un raccourci valide dès qu'une combinaison est complète, accepte une touche seule, laisse la personne poser n'importe quelle touche y compris Échap, offre une sortie sans changement, signale un conflit avec les commandes des contextes qui peuvent être actifs ensemble, et n'enregistre jamais un conflit sans accord explicite de la personne (les formes d'Unreal : Échap enregistré, bouton de remplacement, sortie par clic ailleurs ; leur choix est la question Q-33).
- EX-33 : le sélecteur de couleur est une fenêtre non modale qui reste ouverte quand on clique ailleurs ; la valeur change en direct ; OK valide en une étape d'annulation, Annuler remet l'ancienne valeur sans étape d'annulation, la fermeture par la fenêtre garde la valeur ; les autres modifications faites pendant que le sélecteur est ouvert restent des étapes à part (EDT-F38) ; le sélecteur ne disparaît pas quand le panneau se reconstruit sans que l'objet ait changé.
- EX-34 : quand les onglets ne tiennent pas dans la bande, la bande a une règle écrite (plancher de largeur, défilement ou liste) et l'onglet actif reste visible ; la règle est un réglage.

**Questions pour le design** (à la suite de Q-25)

- Q-26 : **répondue pour la région en 18.16** (Unreal : un réglage de région propre à l'éditeur, distinct de la langue d'affichage et avec une case pour l'activer ; sa valeur par défaut vient de la machine, d'après la lecture) ; reste ouverte : notre champ doit-il refuser à la frappe ou à la validation un texte qui n'est pas un nombre, et avec ou sans message ?
- Q-27 : retiré : le fait était faux (conformité du 2026-11-30). Un clic sur une zone sans focus valide le champ, comme dans Unreal ; il n'y a plus de question.
- Q-28 : que fait notre grille de vignettes avec aucune sélection ? Unreal n'a pas de règle visible (EDT-F33).
- Q-29 : quel plancher de largeur et quel repli (défilement, liste de tous les onglets) pour une bande trop pleine ? Unreal n'en a pas (EDT-F34).
- Q-30 : Échap doit-il fermer le sélecteur de couleur ? Unreal ne le fait pas d'après la lecture ; sur une fenêtre qui n'est pas un menu, on le pense attendu.
- Q-31 : où va le focus après la fermeture du sélecteur de couleur ?
- Q-32 : un clic sur le bouton d'une liste encore ouverte, après un parcours au clavier, doit-il valider la ligne surlignée ou seulement fermer ?
- Q-33 : comment une capture de raccourci permet-elle d'enregistrer Échap et de sortir sans changement ?

### 18.9 Ce qu'Unreal fait bien pour ces pièces : la barre à dépasser

- Un champ de nombre qui calcule des expressions, avec des opérateurs d'affectation en tête, et qui les applique **objet par objet** sur une sélection multiple ; il accepte toujours le point, quelle que soit la région.
- Un champ qui valide en le quittant, quelle que soit la façon de le quitter, et un clic sur un fond qui retire bien le focus.
- Une grille qui passe à la rangée voisine aux bouts et va à la dernière vignette quand la rangée du dessous est plus courte ; sélection étendue par Maj et Ctrl.
- Un sélecteur de couleur non modal, avec aperçu en direct de la valeur, qui se laisse annuler d'un geste et se ferme en une seule étape d'annulation.
- Une capture de raccourci qui valide dès la combinaison complète, détecte les conflits sur les contextes parents et enfants, et propose le remplacement explicite.
- Une liste fermée qui ne change pas de valeur à la molette (pas de changement par accident) mais se règle aux flèches.

### 18.10 Actions et états pilotables de la section 18

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|---|---|---|:---:|---|
| Poser, retirer, remplacer le raccourci d'une commande | action | éditeur de raccourcis des préférences, fichier de configuration d'utilisateur, code | partiel | pas de commande par nom ; le conflit n'est vérifié que par l'interface |
| Choisir la couleur d'une propriété | action | sélecteur de couleur, panneau de détails, scripts (écriture de propriété), code | partiel | le sélecteur lui-même n'est pas pilotable |
| Écrire une valeur numérique ou une expression | action | champ de nombre, scripts, code | partiel | l'évaluateur d'expressions n'est atteint que par l'interface |
| Choisir une valeur dans une liste | action | liste déroulante, scripts, code | partiel | |
| Régler la saisie numérique selon la région | réglage | préférences de l'éditeur, fichier de configuration | partiel | pas de commande à chaud lue |
| Sélectionner des vignettes au clavier | action | navigateur de contenu | non | |
| Lister les onglets d'une bande | lecture | code | non | aucun menu de liste dans la bande |

Trou à ne pas reproduire : aucune de ces actions n'a de commande par nom ni de lecture structurée ; l'interface en est le seul client.

**Limites propres à la section 18 (`[à vérifier]`).** Aucun des sept points n'a été observé en lançant Unreal ; tout est lecture, et la conformité a relu le source pour plusieurs points. Les plus fragiles : la virgule en région à milliers (18.1), la désactivation de la fenêtre côté système (18.5), le sort du clic qui active une autre fenêtre (18.6), l'effet d'Échap dans le sélecteur de couleur et le focus après sa fermeture (18.7), la bande d'onglets très étroite (18.3), l'étape d'annulation d'une réécriture en sélection multiple (18.1) et le sort des modifications imbriquées à l'Annuler du sélecteur (18.7). Les défauts, exigences et questions de cette section ne sont pas repris dans les sections 11 et 14 : ils sont ici (18.8). Pour 18.19, les points non établis sont listés à la fin de la sous-section.

**Sous-sections 18.11 à 18.17 : sept doutes de comportement de l'aperçu de l'éditeur (suite du 2026-11-30).** Suite étroite demandée par le mainteneur (DEC-277) : sept doutes que l'aperçu de l'éditeur a rencontrés. Chaque sous-section dit ce que la personne voit et obtient, ce qui est établi par la lecture et ce qui ne l'est pas. Rien n'a été lancé. Elle a été relue face au source par la conformité, puis corrigée : seul le code fait foi, aucun commentaire du source n'est traduit. Les repères de lecture (fichiers, fonctions) sont dans la trace locale, repères L18-8 à L18-14.

### 18.11 Aucun document ouvert

**Ce que fait Unreal.** Aucun état « aucun document » pour le niveau n'a été trouvé. L'onglet principal de la fenêtre principale est celui du niveau ; **le fermer demande de quitter l'éditeur**. La personne voit d'abord une boîte qui propose d'enregistrer les modifications non enregistrées, et qu'elle peut annuler. L'éditeur peut aussi refuser la fermeture, sans rien demander : fenêtre principale en cours de recréation, débogueur en marche, enregistrement, chargement, ramasse-miettes ou tâche lente en cours (dans ces cas la fermeture est reportée à l'image suivante), importation en cours, calcul d'éclairage en cours, boîte modale ouverte, autre onglet majeur qui refuse de se fermer, ou module qui la refuse. Si tout est accepté, l'éditeur enregistre ses réglages et la position de la fenêtre principale, puis quitte. Au démarrage, l'éditeur charge le dernier niveau ouvert ou le niveau de démarrage du projet, selon un réglage de chargement, **mais seulement si ce nom est valide** : ce qui se passe sinon (un niveau « sans titre » créé, ou autre chose) n'est pas établi `[à vérifier]`. Un niveau neuf existe (création dans les utilitaires de fichiers ; nom par défaut « sans titre » à l'enregistrement).

**Établi :** la fermeture de l'onglet principal demande de quitter, avec la proposition d'enregistrer et les refus listés ; le démarrage charge un niveau quand le nom du dernier niveau ou du niveau de démarrage est valide. **À vérifier :** ce que devient la fenêtre quand aucun nom valide n'existe au démarrage ; ce que fait la fermeture du dernier éditeur d'un contenu (matière, maillage…), que rien n'a lue : ramène-t-elle à l'onglet du niveau, la lecture ne le dit pas `[à vérifier]` ; qu'aucune commande « fermer le niveau » n'existe (non trouvée dans la lecture étroite, menus du niveau seulement) ; ce que montrent barre du haut, panneaux et zone centrale avec un niveau neuf.

### 18.12 Fermer l'onglet de la vue du niveau, ou d'un panneau

**Ce que fait Unreal.** L'onglet de la vue 3D est un onglet ordinaire, **fermable sans refus** : rien ne s'y oppose (aucune vérification de fermeture sur cet onglet), et sa fermeture mémorise la position de la caméra pour la rendre à la réouverture : **cette mémoire ne dure que la session** (elle est en mémoire vive, jamais écrite) et **est oubliée au changement de niveau**. Il n'est ni caché ni gardé. **On le rouvre par le menu des fenêtres de l'éditeur, groupe des vues** (quatre entrées : vue 1 à vue 4, chacune avec une info-bulle « ouvrir un onglet de vue ») ; la même règle vaut pour les panneaux : **détails 1 à 4**, **arborescence du niveau 1 à 4**, navigateur de placement, calques, paramètres du monde, etc. se ferment par leur croix et se rouvrent par le même menu, dans leurs groupes. Une fonction de l'éditeur de niveau sait rouvrir un panneau de détails fermé (le premier dont l'affichage est actualisable et non verrouillé, sinon le premier fermé) `[à vérifier : qui l'appelle, supposé à la sélection d'un acteur]`.

**Le menu des fenêtres, lu :** le menu « Fenêtre » de la barre des menus (info-bulle : ouvrir de nouvelles fenêtres ou onglets) est **rempli automatiquement avec les onglets déclarés** du gestionnaire d'onglets de la fenêtre, rangés par groupe ; les vues se trouvent sous un groupe intitulé « Viewports » (dans le groupe de l'éditeur de niveau), les panneaux de détails et d'arborescence sous les leurs. Choisir une entrée ouvre l'onglet (ou le ramène devant). **Établi :** fermable, caméra mémorisée pour la session seulement, réouverture par le menu des fenêtres. **À vérifier :** ce que montre la zone laissée vide quand la dernière vue disparaît (non lu) ; l'imbrication exacte des groupes dans le menu (sous-menu ou section, selon la profondeur).

### 18.13 Un document qui n'est pas le niveau (éditeur d'une matière, d'un maillage, d'une texture…)

**Ce que fait Unreal.** Chaque éditeur de contenu est un **onglet majeur** de son propre gestionnaire d'onglets : il a **ses propres panneaux** (disposition propre, mémorisée), **sa barre d'outils** et **ses menus** (un menu de fenêtre propre à cet éditeur ; le menu de la fenêtre change selon l'onglet majeur au premier plan). Où il s'ouvre dépend d'un réglage des préférences (« emplacement d'ouverture des éditeurs de contenu »), qui a sept valeurs ; sa valeur par défaut est « par défaut ». Avec cette valeur, le code lit l'emplacement mémorisé **pour ce contenu** (ancré dans la fenêtre principale, ou à part ; « à part » s'il n'y a rien de mémorisé), puis **cherche un onglet vivant de la même sorte** : s'il y a déjà un éditeur de contenu ouvert de ce même emplacement, le nouveau s'ouvre **comme onglet à côté de lui, dans la même pile, donc la même fenêtre**. Sinon il va à la place réservée par la disposition de la fenêtre principale : pour « à part », **une fenêtre flottante des éditeurs de contenu** (une seule zone prévue par la disposition, créée si elle n'est pas ouverte) ; pour « ancré », la pile de la fenêtre principale où se trouve l'onglet du niveau. Résumé : par défaut, un éditeur de contenu s'ouvre comme onglet à côté des éditeurs de contenu déjà ouverts ; s'il n'y en a aucun, dans une fenêtre flottante des éditeurs de contenu ; dans la fenêtre principale, à côté de l'onglet du niveau, si ce contenu y était ancré quand on l'a fermé la dernière fois. **Deux contenus ouverts l'un après l'autre partagent donc une même fenêtre à onglets**, non deux fenêtres. L'emplacement est écrit à la fermeture de l'éditeur, dans les réglages du projet propres à l'utilisateur, seulement pour un contenu déjà enregistré sur disque. Les autres valeurs du réglage : toujours une nouvelle fenêtre (elle cherche elle aussi la place réservée ; qu'elle en crée une neuve quand la fenêtre des éditeurs de contenu est déjà ouverte n'est pas établi `[à vérifier]`), la fenêtre principale, la fenêtre du navigateur de contenu, ou la dernière fenêtre ancrée (avec repli sur une nouvelle fenêtre, la fenêtre principale ou le navigateur). Une fois l'éditeur inséré, **la fenêtre qui le reçoit est amenée devant les autres** ; qu'elle prenne aussi le focus du clavier n'est pas lu `[à vérifier]`. Quand il est dans **une fenêtre à part**, le niveau et ses panneaux restent comme ils étaient, visibles dans leur fenêtre. Quand il est **ancré dans la fenêtre principale**, il est un onglet majeur à côté de celui du niveau : tant qu'il est devant, **les panneaux du niveau ne sont pas affichés** (ils appartiennent à l'onglet du niveau, mis derrière) et reviennent quand on repasse à l'onglet du niveau. Certains éditeurs (séquenceur) s'ouvrent aussi « dans l'éditeur de niveau », comme panneau de celui-ci `[à vérifier : non relu après la première lecture]`.

**Établi :** onglet majeur avec gestionnaire d'onglets propre ; réglage, valeur par défaut et règle de recherche d'un onglet vivant décrites ci-dessus ; menus de fenêtre propres à l'onglet majeur ; fenêtre amenée devant. **À vérifier :** que les panneaux du niveau sont seulement cachés (non détruits) quand l'éditeur de contenu est ancré devant ; le détail des menus et de la barre d'outils par défaut d'un éditeur de contenu (lu seulement dans leur existence) ; la liste des éditeurs « dans l'éditeur de niveau » ; la prise du focus clavier ; le comportement de « toujours une nouvelle fenêtre ».

### 18.14 Échap sur une alerte

**Ce que fait Unreal.** La boîte de message de l'éditeur est une fenêtre modale dont le **bouton principal est le premier de la rangée** (Ok ; Oui ; Continuer pour « annuler, réessayer, continuer »), mis en valeur, et **reçoit le focus à l'ouverture** : **Entrée** et **Espace** activent le bouton qui a le focus (ce sont les touches d'acceptation de la configuration de navigation par défaut, que le bouton lit), et Tab déplace le focus d'un bouton à l'autre ; qu'aucune partie de l'éditeur ne change cette configuration n'a été trouvé (recherche faite dans les dossiers de l'éditeur, rien trouvé) `[à vérifier : recherche non exhaustive]` ; le bouton principal est celui qui reçoit le focus à l'ouverture. **Échap vaut toujours « Annuler »** : la pièce traite la touche en rendant la réponse « Annuler », **quel que soit le jeu de boutons**. Avec un bouton Annuler, c'est donc ce bouton. **Avec seulement Oui et Non, ou seulement Ok, il n'y a pas de bouton Annuler, mais Échap rend quand même la réponse « Annuler »** ; ce qu'en fait l'appelant n'a pas été lu `[à vérifier : traitement de « Annuler » par les appelants Oui/Non]`. **La croix de la fenêtre** (fermeture sans bouton) rend aussi « Annuler », valeur d'initialisation de la réponse. En mode sans surveillance, aucune boîte : la valeur par défaut propre au jeu de boutons est rendue (Ok pour Ok ; Non pour Oui/Non ; Annuler pour Ok/Annuler, Oui/Non/Annuler et Annuler/Réessayer/Continuer ; **Non** pour le jeu à quatre réponses « oui, non, oui à tout, non à tout » ; Oui pour les deux autres jeux « tous », celui avec Annuler et celui avec seulement « oui à tout »). La combinaison Ctrl+C copie le texte du message. Une **autre famille de boîtes** (boîtes personnalisées, avec boutons nommés) associe Échap à la commande « annuler » et Entrée à la commande « confirmer » ; Échap n'y fait quelque chose que si un bouton ou une fonction d'annulation est déclaré.

**Quand la boîte de l'interface ne peut pas être ouverte** (appel hors du fil principal, ou aucune fenêtre modale ne peut être ajoutée), l'éditeur montre à la place **la boîte du système**, dont le comportement d'Échap est le sien et n'a pas été lu `[à vérifier]`. Le point d'entrée général de l'éditeur passe donc par la pièce ci-dessus dans le cas normal seulement.

**Établi :** tout ce qui précède, y compris la réponse « Annuler » sans bouton Annuler. **À vérifier :** la lecture de cette réponse chez les appelants ; Échap dans la boîte du système ; la recherche d'un changement de la configuration de navigation par l'éditeur.

### 18.15 Le focus après une alerte ou une boîte de fichiers

**Ce que fait Unreal.** Aucune restauration explicite « là où j'étais » n'a été trouvée dans la boîte de message. Le mécanisme lu est celui des fenêtres : quand une fenêtre est désactivée, elle **mémorise le widget qui avait le focus clavier**, et à sa réactivation elle **le lui rend** (cause « activation de la fenêtre », qui ne vide pas la sélection de texte), sinon elle prend le focus elle-même ; cela vaut pour la fenêtre principale après la fermeture d'une boîte modale posée au-dessus d'elle. La fenêtre rend d'abord le focus à l'élément qu'on lui a désigné pour cela, s'il y en a un (la boîte de message en désigne un : son bouton principal). **Un champ qui sélectionne tout son texte quand il reçoit le focus** (le champ de nombre, le champ de texte d'une ligne du panneau de détails) **resélectionne tout son texte quand le focus lui est rendu ainsi** : taper aussitôt remplace donc tout. Pour une boîte de fichiers **du système** (lu pour Windows et macOS ; Linux n'est pas lu `[à vérifier]`), l'éditeur ne désactive pas ses fenêtres au sens de l'interface : il **coupe la saisie de toutes ses fenêtres au niveau du système** après avoir fermé menus et bulles, puis la **rétablit** à la fin de la boîte (il répond aux évènements « avant » et « après » une modale du système). Le retour du focus dépend alors de la réactivation de la fenêtre par le système `[à vérifier]`. Le champ qui était en saisie à l'ouverture de la boîte peut, lui, avoir perdu le focus quand la boîte l'a pris, et donc avoir validé son texte `[à vérifier : l'ordre « boîte activée » puis « fenêtre désactivée » ; non lu]`.

**Établi :** le mécanisme de mémoire et de restitution du focus par la fenêtre, la resélection d'un champ qui sélectionne tout au focus, la coupure puis le rétablissement de la saisie pour une boîte de fichiers du système (Windows, macOS). **À vérifier :** son déclenchement exact à l'ouverture d'une boîte modale de l'interface, le retour du focus après une boîte du système, le cas Linux (boîte dessinée par l'interface), et si le champ en saisie valide à l'ouverture.

### 18.16 Le signe décimal d'un champ de nombre (réponse à Q-26)

**Ce que fait Unreal.** Le signe décimal suit **un réglage de région propre à l'éditeur**, ni la région du système en direct, ni la langue d'affichage. Le réglage s'appelle, dans les préférences de l'éditeur (catégorie internationalisation), « région de l'éditeur » (libellé affiché anglais : « Editor Locale », avec l'info-bulle « numbers, dates, times, etc. »), **distinct** du réglage de langue d'affichage. Une **case** voisine (libellé affiché : « Use Localized Numeric Input ») décide si la saisie suit cette région : **cochée par défaut dans la configuration livrée de l'éditeur**. Cette case règle **aussi l'affichage** des nombres (18.1), pas seulement la saisie. Sa valeur est enregistrée dans les réglages de l'éditeur, dans la même section. **Valeur par défaut de la région** : la région demandée se lit dans cet ordre, la première trouvée l'emportant : la ligne de commande, puis les réglages de l'éditeur (la clé propre à la région, puis une ancienne clé commune à la langue et à la région), puis la configuration du moteur et du projet, et **en dernier** la région par défaut de la machine fournie par la couche d'internationalisation `[à vérifier : que cette région par défaut est celle du système ; non relu au niveau de la plateforme]`. **À la saisie, le point est toujours accepté** (lecture neutre en second essai) **et la virgule l'est aussi quand la région de l'éditeur l'emploie comme signe décimal** (case cochée) ; si la case est décochée, seul le point est reconnu. Un séparateur de milliers n'est jamais accepté en saisie (18.1).

**Établi :** tout ce qui précède, sauf que la région par défaut de la machine soit celle du système, qui reste `[à vérifier]`.

### 18.17 Un raccourci déjà pris, remplacé

**Ce que fait Unreal.** Quand la personne confirme le remplacement, **l'autre commande ne perd la combinaison que dans l'emplacement qui la porte** : chaque commande a **deux emplacements** (principal et secondaire), et le remplacement vide chaque emplacement de l'autre commande dont la combinaison est égale à la nouvelle ; son autre emplacement reste, **la commande n'est pas dépouillée entièrement**. La ligne de l'autre commande montre alors la case de cet emplacement **vide**, avec le texte d'aide invitant à taper une nouvelle combinaison. (Le rappel de la combinaison par défaut dans la case n'apparaît que **pendant** la capture dans cette case, pas sur une ligne au repos.) **Retour possible :** il n'existe **pas d'annulation du remplacement** (aucune pile d'annulation lue dans cet éditeur de raccourcis) ; en revanche, **une flèche de remise à la valeur par défaut apparaît sur la ligne de chaque commande dont un emplacement diffère de son défaut** : elle rend à cette commande **ses deux combinaisons par défaut** (les deux emplacements) en une fois ; l'info-bulle de la ligne rappelle les combinaisons par défaut, principale et secondaire. **La remise par défaut ne cherche aucun conflit** : elle pose les deux combinaisons par défaut sur la commande remise, sans rien demander. La combinaison passe alors, dans la table des liaisons du contexte, à la commande remise, **tandis que l'autre commande, qui l'avait prise, continue de l'afficher sur sa ligne** ; rien n'est signalé à la personne (Q-36).

**Établi :** remplacement par emplacement, deux emplacements, case vidée, remise par défaut de la ligne sans recherche de conflit, absence d'annulation du remplacement. **À vérifier :** ce que fait alors la commande qui affiche encore la combinaison quand la touche est pressée (laquelle des deux répond) ; non lu.

### 18.18 Exigences et questions tirées des sous-sections 18.11 à 18.17 (à la suite de EX-34 et de Q-33)

- EX-35 : fermer l'onglet principal du niveau demande de quitter l'éditeur, après avoir proposé d'enregistrer les modifications (on peut annuler) ; l'éditeur peut refuser dans les cas listés en 18.11 ; l'état « aucun document » n'existe pas dans Unreal (18.11) ; ce qui se passe quand aucun niveau valide n'est à charger au démarrage n'est pas établi.
- EX-36 : chaque onglet de vue ou de panneau se ferme sans refus et se rouvre par le menu des fenêtres, dans un groupe par sorte de panneau ; la caméra de la vue est mémorisée à la fermeture, pour la session seulement, et oubliée au changement de niveau (18.12).
- EX-37 : un éditeur de contenu a ses propres panneaux, barre d'outils et menus ; son emplacement d'ouverture est un réglage ; par défaut il s'ouvre comme onglet à côté des éditeurs de contenu déjà ouverts, sinon dans une fenêtre flottante des éditeurs de contenu, sinon dans la fenêtre principale à côté du niveau si le contenu y était ancré (18.13).
- EX-38 : dans une alerte, Entrée et Espace activent le bouton qui a le focus, et le bouton principal l'a à l'ouverture ; Échap rend « Annuler » et la croix aussi, y compris quand aucun bouton Annuler n'existe (18.14) ; ce que l'appelant fait de cette réponse n'est pas lu, et sa forme est la question Q-34.
- EX-39 : à la fermeture d'une alerte, le focus clavier revient au widget qui l'avait dans la fenêtre appelante ; pour une boîte de fichiers du système, la saisie des fenêtres est coupée puis rétablie et le retour du focus dépend du système ; un champ qui sélectionne tout au focus resélectionne son texte quand le focus lui revient (18.15).
- EX-40 : le signe décimal suit un réglage de région de l'éditeur, avec une case pour l'activer, qui règle aussi l'affichage ; la région se lit dans l'ordre : ligne de commande, réglages de l'éditeur, configuration du moteur et du projet, puis la région par défaut de la machine (18.16).
- EX-41 : le remplacement d'un raccourci ne vide que l'emplacement en conflit de l'autre commande ; chaque ligne modifiée offre une remise par défaut, qui ne cherche aucun conflit (18.17).
- Q-34 : sur une alerte Oui/Non ou Ok, faut-il que Échap vaille « Annuler » (Unreal) ou « Non » / « Ok » ? Quel traitement un appelant donne-t-il à « Annuler » sans bouton Annuler ?
- Q-35 : une alerte ouverte pendant la saisie d'un champ le fait-elle valider ?
- Q-36 : une remise par défaut qui recrée un conflit doit-elle le signaler ? (Unreal ne signale rien : 18.17.)

### 18.19 Où va une touche quand la main est sur un panneau

*Lu le 2026-12-04, à la demande du mainteneur (DEC-277, DEC-279). Source lu seulement, rien lancé. Repères de lecture : L18-15 de la trace locale. Chaque phrase non établie par la lecture porte `[à vérifier]`.*

**Le chemin d'une touche.** Quand une touche est enfoncée, l'application la propose d'abord, avant tout, à des filtres d'entrée globaux, qui peuvent la prendre ; pendant un glisser-déposer, Échap annule le glisser-déposer et s'arrête là. Sinon elle suit le **chemin du focus clavier** : de la fenêtre jusqu'à la pièce qui a le focus (la plus profonde), puis **en sens inverse**, de cette pièce vers ses parents, la fenêtre en dernier. Il y a donc deux passages : un passage descendant (n'importe quelle pièce du chemin peut prendre la touche avant les pièces plus profondes), puis le passage normal qui remonte. Une pièce désactivée est sautée. La première pièce qui répond « pris » arrête la touche. Si aucune pièce du chemin n'a pris la touche, l'application la donne à un **dernier recours global** : dans l'éditeur, la liste de commandes de la fenêtre principale (annuler, rétablir, tout enregistrer, plein écran…), puis les commandes de jeu en cours ; ce recours est coupé pendant une tâche lente. Aucune pièce du niveau n'utilise le passage descendant (établi pour l'éditeur de niveau, ses panneaux de détails, d'arbre et de contenu ; non cherché ailleurs `[à vérifier]`).

**Comment une commande « prend » la touche.** Une liste de commandes cherche, pour la combinaison tapée, la commande liée dans ses contextes (et ceux de ses listes parentes), l'un après l'autre, dans un ordre qu'aucune règle lue ne fixe `[à vérifier]` ; une commande trouvée sans action dans cette liste fait passer au contexte suivant ; la première commande trouvée qui a une action décide (EDT-F46). Si la commande existe **et peut s'exécuter**, elle s'exécute et la touche est prise. Si la commande existe mais **ne peut pas** s'exécuter (rien à supprimer, rien de choisi), la liste répond « pas pris » et la touche **continue de remonter**. Pendant un glisser-déposer, aucune liste ne traite de touche. Une touche maintenue n'est répétée que pour les commandes qui l'autorisent. En mode d'exécution pas à pas (débogage), les commandes de l'éditeur de niveau sont coupées.

**Les niveaux d'une commande.** L'éditeur de niveau est une pièce qui contient tous ses panneaux rangés dans la fenêtre (vue, arbre, détails, contenu, barres, barre d'état). Elle a sa liste de commandes (dont celle de la session de jeu), qu'elle essaie quand une touche remonte jusqu'à elle ; ses modes actifs (paysage, feuillage…) passent avant elle. La vue 3D a sa propre liste, qui **hérite** de celle de l'éditeur de niveau : la vue connaît tout, l'éditeur de niveau ne connaît pas les commandes de la vue.

| Action | Qui la tient | Touche par défaut (déclarée pour Windows et Linux ; sur macOS, seules dupliquer, changer de repère et tout montrer déclarent une variante avec l'autre modificateur ; la touche physique de chaque modificateur sur le Mac est à vérifier, voir 18.4 `[à vérifier]`) |
|---|---|---|
| Supprimer la sélection | éditeur de niveau (tous les panneaux) | Suppr, ou Retour arrière |
| Dupliquer | éditeur de niveau | Ctrl+D |
| Couper, copier, coller | éditeur de niveau (le champ de texte a les siens, prioritaires ; le navigateur de contenu a copier et coller, pas couper : Ctrl+X y remonte vers l'éditeur de niveau `[à vérifier : effet observé]`) | Ctrl+X, Ctrl+C, Ctrl+V |
| Renommer | éditeur de niveau (l'arbre a aussi la sienne) | F2 |
| Tout sélectionner | éditeur de niveau (une liste d'éléments, elle, sélectionne ses lignes) | Ctrl+A |
| Tout désélectionner | éditeur de niveau | Échap |
| Masquer ou montrer la sélection et ses enfants | éditeur de niveau | H (tout montrer : Ctrl+H ; montrer la sélection et ses enfants : Maj+H) |
| Cadrer la sélection (vue active) | éditeur de niveau ; la vue a aussi la sienne ; l'arbre fait défiler jusqu'à l'élément puis laisse passer | F |
| Enregistrer le niveau | éditeur de niveau | Ctrl+S |
| Tout enregistrer | application entière (dernier recours) | Ctrl+Maj+S |
| Annuler, rétablir | application entière (dernier recours) ; un champ de texte garde d'abord son historique propre | Ctrl+Z ; Ctrl+Y ou Ctrl+Maj+Z |
| Jouer (relancer la dernière session) | éditeur de niveau et application entière | Alt+P |
| Arrêter la session de jeu | commandes de jeu (même touche que « tout désélectionner » ; l'ordre entre les deux n'est pas établi `[à vérifier]`) | Échap |
| Outils de transformation : sélectionner, déplacer, tourner, mettre à l'échelle | **la vue 3D seule** | Q, W, E, R |
| Changer de repère (monde, local) | la vue seule | Ctrl+~ |
| Magnétisme : activer la grille de position, de rotation, d'échelle | éditeur de niveau (**aucune touche par défaut**) | — |
| Magnétisme : inverser provisoirement pour l'outil courant | commande de la vue, mise en œuvre dans les interactions de la vue `[à vérifier : active par défaut ?]` | X |
| Vol de la caméra au clavier | **la vue seule** : l'état des touches ne vient que des touches reçues par la vue, avec le bouton droit enfoncé `[à vérifier : conditions exactes du vol]` | W, A, S, D, Q, E |
| Signets de caméra : aller à, poser | la vue seule | 1 à 0 ; Ctrl+1 à Ctrl+0 |
| Fermer l'onglet de la pile qui a la main | la pile d'onglets (elle est dans le chemin quand la main est dans un de ses onglets) | Ctrl+W |

**Qui a la main après un clic.** Après le traitement d'un appui, si aucune pièce n'a pris ni demandé le focus, il va à la **pièce la plus profonde sous le pointeur qui sait le recevoir** (confirme 18.5). Pièces qui le savent, établies : la vue 3D, les listes et arbres (dont l'arbre du panneau de détails et l'arbre de la scène), les cases à cocher, les boutons de la barre d'état, les champs de saisie, les champs de nombre (même hors saisie), le panneau d'onglets (**la pile**), la pièce de l'éditeur de niveau elle-même, la fenêtre. Pièces qui ne le savent pas : un libellé, un fond, un en-tête d'onglet, un panneau de détails entier, **un bouton de barre d'outils construite par le système de menus** (cas de la barre de l'éditeur de niveau). Comme la pile d'onglets le sait, **un clic sur un fond ou un libellé d'un panneau range la main sur la pièce la plus proche qui la reçoit : l'arbre ou la liste du panneau quand le libellé y est (panneau de détails, arbre de la scène), sinon la pile de ce panneau** : la main reste à l'intérieur de l'éditeur de niveau, donc ses commandes continuent de jouer, mais la vue 3D a perdu la main (ses lettres ne jouent plus). Un clic gauche sur le fond d'une liste ou d'un arbre, sans Ctrl ni Maj, vide en plus sa sélection ; dans l'arbre de la scène, cette sélection est recopiée vers les acteurs, qui sont donc désélectionnés (établi pour la fonction lue ; tous les cas de recopie `[à vérifier]`). Un clic gauche sur l'en-tête d'un onglet active l'onglet et donne la main au contenu s'il sait la recevoir (la vue, l'éditeur de niveau lui-même pour l'onglet du niveau) ; sinon elle va à la pile.

**Ce qui rend la main à la vue 3D.** Tout appui de souris dans la vue, **gauche, droit ou milieu**, lui donne le focus clavier et la capture (la vue prend la main sur l'appui, avant le relâchement). Exception : un appui qui ouvre aussitôt un menu ne lui donne pas la main. Le survol seul ne change rien. Quand un menu se ferme, la fenêtre redonne la main à la pièce qui l'avait avant l'ouverture `[à vérifier : sur chaque plateforme]`. Un clic dans la vue **change la sélection** : le clic gauche sur du vide désélectionne tout (une étape d'annulation), sauf avec Ctrl ; le clic gauche sur un acteur le choisit (avec Ctrl il le bascule, avec Maj il l'ajoute) ; le clic droit sur un acteur non choisi le choisit seul puis ouvre le menu, sur un acteur déjà choisi ouvre le menu sans rien changer, sur du vide ouvre le menu sans désélectionner ; le clic milieu ne change pas la sélection (il sert au déplacement de la vue ; avec Alt il pose le pivot ; avec Ctrl il ouvre le menu des options de la vue). La sélection se décide au relâchement, sans glissement. **Ce que la personne voit de la main.** La vue où l'on édite en dernier porte un trait fin de couleur en haut ; il reste quand la main quitte la vue (un clic sur un panneau ne l'éteint pas), si bien qu'il ne dit pas où vont les touches. Une pièce ne montre un cadre de focus que si elle l'a reçu par la navigation au clavier (Tab, flèches), jamais après un clic.

**Les pièces qui gardent des touches pour elles.** Le champ de texte en saisie prend les flèches, Début, Fin, Entrée, Suppr, Retour arrière (avec leurs variantes de mot), les raccourcis de texte (couper, copier, coller, annuler et rétablir de son historique) et **toute touche qui tape un caractère sans Ctrl ni Alt** (donc les lettres d'outil, H, F ne remontent jamais) ; un champ en lecture seule ne prend ni Suppr ni Retour arrière. Ne remontent pas : ce qu'il a pris. Remontent : Échap quand il n'y a ni sélection de texte ni texte à remettre, Ctrl+lettre non prise par lui (Ctrl+D…) `[à vérifier : effet observé]`, annuler s'il n'a rien à annuler. Un champ de nombre qui a la main mais pas la saisie : les flèches Haut et Droite augmentent la valeur d'un pas, Bas et Gauche la diminuent, chaque appui étant une validation ; Entrée passe en saisie ; Échap pendant un glissement l'annule ; Suppr remonte. Le navigateur de contenu garde Suppr, F2, copier, coller et la recherche rapide à la lettre (les lettres n'atteignent donc pas la vue) ; quand sa liste de fichiers ou de dossiers a la main, sa suppression **répond « prise » même quand rien n'est choisi**, si bien que Suppr n'atteint pas l'éditeur de niveau (établi pour la forme actuelle du navigateur `[à vérifier : la nouvelle forme]`). En revanche, quand un fichier ou un dossier est choisi mais ne peut pas être supprimé, la commande ne peut pas s'exécuter : la touche n'est pas prise et remonte (ligne de « Comment une commande prend la touche ») ; qu'elle supprime alors l'acteur choisi n'a pas été observé `[à vérifier]`. L'arbre de la scène prend les flèches (elles changent la sélection d'acteurs), F2 ; **il ne prend ni Suppr ni les autres commandes d'édition de la scène** (il les laisse remonter), sauf pour des dossiers. Une liste d'éléments prend Ctrl+A pour ses propres lignes si elle accepte la sélection multiple.

**Ce qui est établi** : tout ce qui précède, par lecture, sauf ce qui porte `[à vérifier]`. Rien n'a été lancé. **Ce qui ne l'est pas** : l'ordre dans lequel une liste parcourt ses contextes (Échap : tout désélectionner ou arrêter le jeu) `[à vérifier]` ; l'effet sur la scène des combinaisons qu'un champ de texte laisse remonter (Ctrl+D, Ctrl+H, F2), et si un champ du panneau de détails les prend par ailleurs `[à vérifier]` ; Échap dans chaque champ du panneau de détails, qui peut régler autrement la remise du texte `[à vérifier]` ; la nouvelle forme du navigateur de contenu, qui répond « pas pris » par défaut `[à vérifier]` ; Ctrl+D et Ctrl+X dans le navigateur de contenu, qui n'y sont liés à rien et remonteraient vers l'éditeur de niveau `[à vérifier]` ; un panneau détaché dans sa propre fenêtre, déduit de la structure, sans recherche d'un autre chemin qui ramènerait les commandes `[à vérifier]` ; la touche physique du Mac pour chaque modificateur (18.4) `[à vérifier]` ; les conditions exactes du vol de la caméra `[à vérifier]` ; le retour de la main après la fermeture d'un menu, sur chaque plateforme `[à vérifier]` ; le magnétisme provisoire (X), actif ou non par défaut `[à vérifier]` ; les barres d'outils construites sans le système de menus, qui savent recevoir le focus (lesquelles) `[à vérifier]` ; le clic sur la barre d'outils posée dans la vue 3D, dont la main irait à la vue, déduit et non lu `[à vérifier]` ; le passage descendant, non cherché hors de l'éditeur de niveau et de ses panneaux `[à vérifier]` ; Suppr dans le navigateur de contenu quand le choix ne peut pas être supprimé : la touche remonte, mais qu'elle supprime alors l'acteur choisi n'a pas été observé `[à vérifier]`.

**Ce qu'Unreal fait bien : la barre à dépasser.**

- Une seule règle pour toutes les touches : de la pièce qui a la main vers la fenêtre, puis un dernier recours global ; une commande qui ne peut pas s'exécuter laisse passer la touche au lieu de l'avaler.
- Les commandes d'édition de la scène jouent de tous les panneaux de l'éditeur de niveau, sans avoir à cliquer d'abord dans la vue ; annuler, rétablir et tout enregistrer jouent de partout.
- Un champ en saisie garde les caractères : une lettre tapée dans un champ ne change jamais d'outil.
- Le navigateur de contenu retient Suppr quand rien n'y est choisi.
- Tout appui de souris dans la vue lui rend la main, sans clic de plus.

**Défauts**

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|---|---|---|---|:---:|:---:|
| EDT-F41 | Retour arrière supprime l'acteur choisi, de partout dans l'éditeur de la scène | La commande de suppression a deux touches, Suppr et Retour arrière, et la touche remonte jusqu'à l'éditeur de niveau depuis tout panneau qui ne la prend pas | Un Retour arrière perdu (main sur un fond, sur une case, sur un arbre) supprime des acteurs ; l'annulation les rend | hors liste | moyenne |
| EDT-F42 | Deux familles de commandes que rien ne distingue pour la personne | Les commandes d'édition jouent de partout dans l'éditeur de niveau ; les lettres d'outil et le vol de caméra ne jouent que dans la vue ; un simple clic sur un fond ou un libellé déplace la main de la vue vers l'arbre ou la pile du panneau | Après un clic sur un libellé ou un bouton de barre, F ou H jouent mais W, E, R ne font plus rien, alors que le trait de la vue active reste allumé et qu'aucun cadre ne montre la pièce qui a la main après un clic | hors liste | moyenne |
| EDT-F43 | Échap remonte jusqu'à « tout désélectionner » quand un champ n'a rien à annuler | Le champ de texte ne prend Échap que pour une recherche, une sélection de texte ou un texte à remettre ; sinon il remonte `[à vérifier : pour chaque champ du panneau de détails]` | Un Échap pour quitter un champ peut vider la sélection et donc le panneau de détails | hors liste | moyenne `[à vérifier]` |
| EDT-F44 | Une combinaison de commande non prise par un champ de texte atteint l'éditeur de niveau | Seules les touches qui tapent un caractère sans Ctrl ni Alt sont gardées par le champ ; Ctrl+D, Ctrl+H, F2 remontent | Un raccourci tapé en saisie peut agir sur la scène `[à vérifier : observé nulle part]` | hors liste | basse `[à vérifier]` |
| EDT-F45 | Un panneau détaché dans sa propre fenêtre perd les commandes de l'éditeur de niveau | La pièce de l'éditeur de niveau n'est plus un parent du chemin : seul le dernier recours global joue (annuler, rétablir, tout enregistrer, jouer) | Suppr, copier, F n'agissent plus dans ce panneau `[à vérifier : non observé, déduit de la structure]` | hors liste | moyenne `[à vérifier]` |
| EDT-F46 | Une touche en conflit entre commandes : le premier contexte trouvé décide | Dès qu'une commande liée à la combinaison existe mais ne peut s'exécuter, la recherche s'arrête et ne regarde pas les autres contextes (cas d'Échap : désélectionner contre arrêter le jeu) `[à vérifier : ordre des contextes]` | Une touche peut ne rien faire alors qu'une autre commande l'aurait traitée | hors liste | basse `[à vérifier]` |

Raison du « hors liste » : aucun défaut de D1–D16 ne porte sur le routage des touches.

**Exigences pour le design** (à la suite de EX-41 ; demandes tirées de ce que fait Unreal, au moins aussi bien, à peser avec les règles écrites du mainteneur)

- EX-42 : une touche suit le chemin du focus de la pièce la plus profonde vers la fenêtre ; la première pièce qui la prend l'arrête ; une commande qui ne peut pas s'exécuter la laisse remonter ; un dernier recours global traite annuler, rétablir, tout enregistrer, puis les commandes de jeu (jouer, arrêter), sauf pendant une tâche lente.
- EX-43 : tous les panneaux rangés dans la fenêtre de l'éditeur de la scène (arbre, détails, vue, contenu, barres, barre d'état) partagent les commandes d'édition de la scène (supprimer, dupliquer, couper, copier, coller, renommer, tout sélectionner, tout désélectionner, masquer, cadrer, enregistrer, jouer) sans que la main soit dans la vue, sauf ce qu'un panneau garde pour lui (EX-47, EX-48 ; le navigateur de contenu a ses propres supprimer, copier, coller et renommer, mais pas couper).
- EX-44 : les outils de transformation, le vol de caméra, les signets de caméra et le magnétisme provisoire à la lettre (actif par défaut ou non dans Unreal : `[à vérifier]`) ne jouent que quand la vue a la main ; ce que devient une lettre d'outil tapée dans un autre panneau est la question Q-41.
- EX-45 : un clic sur un fond, un libellé ou un bouton de barre ne sort jamais la main de l'éditeur de la scène, de sorte que les commandes d'édition continuent de jouer ; après un clic sur un fond ou un libellé, elle va au panneau (ou à l'éditeur) le plus proche qui la reçoit ; après un clic sur un bouton de barre d'outils, la garder à la vue 3D ou la ranger sur le panneau est la question Q-38.
- EX-46 : tout appui de souris dans la vue lui donne la main ; le survol non ; un appui qui ouvre aussitôt un menu ne la lui donne pas ; la sélection par clic suit le paragraphe « Ce qui rend la main à la vue 3D » ci-dessus : au relâchement, sans glissement ; clic gauche sur du vide : tout désélectionner, sauf avec Ctrl ; clic gauche sur un acteur : le choisir seul, avec Ctrl le basculer, avec Maj l'ajouter ; clic droit sur un acteur non choisi : le choisir seul, puis le menu ; clic droit sur un acteur déjà choisi ou sur du vide : le menu, sans rien changer ; clic milieu : aucun changement.
- EX-47 : un champ en saisie garde pour lui les caractères, Suppr, Retour arrière, les flèches et les raccourcis de texte ; il ne laisse jamais une lettre atteindre une commande de la scène ; ce que deviennent les combinaisons avec Ctrl qu'il ne prend pas est la question Q-42 (Unreal les laisse remonter : EDT-F44).
- EX-48 : le navigateur de contenu garde Suppr quand il a la main, que rien n'y soit choisi ou que le choix ne puisse pas être supprimé : un acteur n'est jamais supprimé depuis lui (Unreal laisse remonter la touche dans le second cas `[à vérifier]`).
- EX-49 : aucun raccourci d'édition de la scène n'a de variante dangereuse sur une touche qui peut être tapée par mégarde (Retour arrière) sans choix du mainteneur (Q-37).
- EX-50 : chaque pièce dit à l'écran si elle a la main (focus visible) pour que la personne sache où vont les touches.
- EX-51 : quand deux commandes de contextes différents veulent la même touche là où la main se trouve, celle qui répond est fixée par une règle écrite et la même à chaque fois (Unreal : premier contexte trouvé, ordre non fixé, EDT-F46).

**Questions pour le design** (à la suite de Q-36)

- Q-37 : Retour arrière doit-il supprimer un acteur choisi, comme Unreal ? Unreal le fait de partout dans l'éditeur de la scène. **Réponse du mainteneur (2026-12-04, DEC-286) : oui, comme Unreal.**
- Q-38 : un clic sur un bouton de barre d'outils doit-il garder la main à la vue 3D, ou la ranger sur le panneau (Unreal : sur la pile du panneau) ? **Réponse du mainteneur (2026-12-04, DEC-286) : comme Unreal.**
- Q-39 : Échap, quand un champ n'a rien à annuler, doit-il remonter et désélectionner (Unreal : oui d'après la lecture, EDT-F43) ? Voir EX-29, qui fait abandonner la saisie par Échap dans tous les champs.
- Q-40 : un panneau détaché dans sa propre fenêtre garde-t-il les commandes d'édition de la scène ?
- Q-41 : une lettre d'outil tapée dans un autre panneau (arbre, détails) doit-elle être ignorée (Unreal) ou transmise à la vue ?
- Q-42 : une combinaison avec Ctrl qu'un champ en saisie ne prend pas (Ctrl+D, Ctrl+H) doit-elle agir sur la scène (Unreal, d'après la lecture) ou être retenue par le champ ?
- Q-43 : pendant une session de jeu, Échap doit-il arrêter le jeu avant de désélectionner, ou l'inverse ? (Unreal : ordre non établi, EDT-F46 ; EX-51 demande seulement que la règle soit écrite et la même à chaque fois.)

**Actions et états pilotables liés à la main et aux touches**

| Action ou état | Nature | Canal dans Unreal | Pilotable sans interface graphique ? | Remarque |
|---|---|---|:---:|---|
| Exécuter une commande d'édition de la scène (supprimer, dupliquer…) | action | commande nommée de l'éditeur de niveau, liste de commandes, console | partiel | la console a une commande de texte qui supprime la sélection ; les autres n'ont pas de nom pilotable `[à vérifier]` |
| Lire quelle pièce a le focus clavier | lecture | code de l'interface (inspecteur de widgets) | non | pas de lecture structurée du focus |
| Donner le focus à la vue | action | code, clic | non | |
| Lister les raccourcis liés à une touche, par contexte | lecture | éditeur de raccourcis des préférences, code | partiel | aucune commande par nom (voir 18.10) |
| Changer d'outil de transformation, de repère ; aller à un signet ou en poser un ; inverser le magnétisme | action | liste de commandes de la vue (raccourci, barre de la vue), code | non `[à vérifier]` | ne joue que si la vue a la main |
| Jouer, arrêter la session de jeu | action | raccourci, barre d'outils, code | partiel `[à vérifier]` | Échap partagé avec « tout désélectionner » (EDT-F46) |
| Être averti que la main change de pièce | événement | code de l'interface | non | aucun abonnement hors du code |
| Lier une touche à une commande, par contexte | réglage | éditeur de raccourcis des préférences, fichier de configuration d'utilisateur | partiel | voir 18.10 |
| Pièce qui a la main, dans le chemin d'une touche (ordre, pièces sautées) | lecture | aucun | non | le chemin ne se lit nulle part |

Trou à ne pas reproduire : le focus clavier et le chemin d'une touche ne se lisent ni ne se pilotent par commande nommée.

## 19. Lectures du 5 décembre 2026 : ancrage, arbre de la scène, manipulateurs, vues, raccourcis, opérations sur la scène, dessin, inspecteur, document, mode sans fenêtre (DEC-290)

Section 19 (sous-sections 19.1 à 19.11) ajoutée pour finir la spec avant le premier éditeur (P3b). Elle comble les manques annoncés en § 15 : panneaux ancrables et leurs points d'accroche, arbre de la scène, manipulateurs, vues multiples, raccourcis, opérations structurelles et leur annulation, dessin de l'éditeur dans la vue 3D, catalogue de l'inspecteur, document de scène, mode sans fenêtre. Les éditeurs spécialisés et l'extensibilité restent pour P8 et ne sont pas lus ici. Méthode : source lu seulement, rien lancé ; repères dans la trace locale, entrées L19-n. Les numéros des défauts (EDT-F47 et suivants), des exigences (EX-52 et suivantes) et des questions (Q-44 et suivantes) continuent ceux des sections 11, 14 et 18. Chaque phrase non établie par la lecture porte `[à vérifier]`. Selon la règle du mainteneur (DEC-277), chaque section dit ce que la personne voit et obtient ; c'est cette logique que le design reprend, au moins aussi bien.

### 19.1 Les panneaux ancrables et leurs points d'accroche

**Ce que la personne voit.** Chaque fenêtre de l'éditeur est une **zone d'ancrage** : une arborescence de **séparateurs** (horizontaux ou verticaux) qui contiennent des **piles d'onglets** (une bande d'onglets au-dessus d'un contenu : un seul onglet est au premier plan). Une pile peut cacher sa bande d'onglets (la vue 3D de la disposition par défaut le fait). Chaque nœud (séparateur ou pile) a un **poids** relatif dans son parent ; les poids sont des fractions, pas des pixels. Une pile peut avoir une taille minimale. Les poignées entre deux nœuds font 5 unités, avec un minimum de 20 unités par nœud.

**Les rôles d'un onglet.** Un onglet est de l'un de quatre rôles : **majeur** (le niveau lui-même, les éditeurs d'asset, au plus 210 × 50 unités dans la bande), **panneau** (la taille minimale de 160 × 25 unités au plus), **document**, ou **nomade** (un panneau global qui peut aller dans n'importe quelle bande de n'importe quel gestionnaire d'onglets). Sans nom, un onglet est réduit à 53 unités de large. Chaque panneau est enregistré par un **identifiant** auquel est lié un fabricant : la disposition ne contient que des identifiants, jamais les panneaux eux-mêmes ; un onglet **fermé** peut rester dans la disposition comme repère : le rouvrir le remet à sa place.

**Glisser un onglet : où il peut aller.**

1. Dès le début du glissement, une **fenêtre-fantôme** (45 % d'opacité) suit le curseur ; si l'onglet était seul dans sa pile, elle apparaît tout de suite.
2. Au-dessus de la **bande d'onglets** d'une autre pile : le fantôme disparaît et la bande montre l'endroit d'insertion ; lâcher y insère l'onglet à cette position.
3. Au-dessus du **corps** d'une pile : une croix de cibles apparaît. Une zone de bord a pour largeur **30 % de la taille du nœud** dans chaque axe, bornée entre **5** et **150 unités** ; les quatre zones de bord sont découpées par les **diagonales** du rectangle (la zone gauche, la zone haut… se rejoignent aux coins). **Au-delà de la bande de bord, au centre du nœud, il n'y a pas de cible** : pour empiler, on vise la bande d'onglets (seule une zone d'ancrage vide montre une cible centrale). Survoler une zone fait **changer de forme le fantôme** en **0,1 s** (facilité quadratique en sortie) pour couvrir **la moitié** du nœud visé de ce côté, teinté ; lâcher dépose l'onglet dans une **nouvelle pile** de ce côté.
4. Ailleurs : lâcher crée une **nouvelle fenêtre flottante** à la position du fantôme, de la taille du fantôme (au plus 800 unités sur le grand côté, jamais réduite sous le dixième) ; un onglet majeur ou nomade est fils de la fenêtre racine.

**Ce qu'un onglet peut rejoindre.** Un onglet nomade : toute bande, et toute autre zone sauf celle du gestionnaire global pour les cibles de bord ; un onglet majeur : seulement une **bande** de son propre gestionnaire (jamais une scission), ou une zone vide ; les autres : leur gestionnaire d'origine seulement. Aucun onglet ne peut aller dans son propre contenu.

**Comment une nouvelle pile s'insère.** Le séparateur parent compare son orientation à celle du côté demandé : si elle correspond, la nouvelle pile s'insère avant (gauche, haut) ou après (droite, bas) la pile visée ; si elle ne correspond pas et que le séparateur n'a qu'**un seul enfant**, il **change d'orientation** ; sinon un **nouveau séparateur** est créé à la place de la pile visée, qui contient la pile visée et la nouvelle. La nouvelle pile reçoit **le même poids que la pile visée** (EDT-F49).

**Fermer et nettoyer.** Fermer le dernier onglet d'une pile retire la pile ; un séparateur vide ou à un seul enfant est aplati ; une zone d'ancrage vide ferme sa fenêtre (ou, pendant un glissement, **la cache** jusqu'à la fin du geste, car certaines plateformes ne permettent pas de détruire une fenêtre pendant un glissement). Des commandes ferment les autres onglets, ceux à droite ou ceux à gauche de l'onglet visé, selon leur rôle (document, majeur ou tous).

**Tiroirs latéraux.** Un onglet peut être rangé dans une **barre latérale** et s'ouvrir en **tiroir** par-dessus le contenu : ouverture et fermeture en **0,15 s** (quadratique en sortie), mode « réactif » du limiteur (spec de l'interface § 18.3), poignée de redimensionnement sur le bord. Les règles de fermeture à la perte du focus ne sont pas lues `[à vérifier]`.

**La disposition par défaut du niveau** (valeurs du code ; poids relatifs). Une zone horizontale à deux colonnes : à gauche (poids 1) un séparateur vertical avec en haut (0,75) une rangée de trois nœuds : une bande étroite sans onglets (0,15, pour les barres d'outils verticales), un séparateur de 0,3 (le panneau de placement, fermé, et un nœud libre « en bas à gauche »), et la **vue 3D** (1,0, sans bande d'onglets) ; en bas (0,4) une pile avec le navigateur de contenu, le séquenceur et le journal, fermés au départ ; à droite (0,25) un séparateur vertical : l'**arbre de la scène** et les calques (0,4 ; l'arbre ouvert), puis le **panneau de détails** (ouvert) et les réglages du monde (fermés). Les poids ne sont pas des pourcentages : le séparateur les rapporte à leur somme `[à vérifier : normalisation, lue en 18.1 de la spec de l'interface par la redistribution d'un déplacement de poignée]`. Des **identifiants d'extension** (zone du haut, barre verticale, panneau en bas à gauche) marquent les endroits où un module peut ajouter des onglets : l'extensibilité est lue en P8.

**L'enregistrement et la restauration.**

- La disposition est **nommée avec un numéro de version** (celle du niveau est v1.8 dans le code lu). Elle est écrite dans un fichier de données structuré, dans le dossier de réglages de l'utilisateur ; un ancien fichier de configuration est lu à défaut.
- **Chaque changement** (déplacer une poignée, ouvrir, fermer, glisser un onglet) **demande** un enregistrement : un minuteur de **5 secondes**, **réarmé à chaque demande** ; l'enregistrement a lieu quand l'utilisateur s'arrête 5 s, et, d'après la lecture, à la fermeture de l'application `[à vérifier]`. Pendant un glissement d'onglet, l'enregistrement différé est suspendu.
- Au démarrage : on cherche la disposition au nom courant ; si elle est absente, mais qu'une **version plus ancienne** existe, les anciennes clés sont **supprimées**, un avertissement est écrit dans le journal, et **la disposition par défaut est utilisée** ; une boîte de dialogue ne s'affiche que si l'utilisateur a demandé le chargement (pas au démarrage, pour éviter les plantages). Si la zone principale n'a aucun onglet valide, ou si la restauration échoue, la disposition par défaut est utilisée et un avertissement est écrit.
- Des dispositions nommées peuvent être enregistrées et chargées par l'utilisateur ; leur menu n'a pas été lu `[à vérifier]`.

**Coûts (lecture).** Un glissement d'onglet crée une **fenêtre native** (le fantôme) et la déplace à chaque mouvement (EDT-F47). Chaque redimensionnement de poignée déclenche des demandes d'enregistrement ; le minuteur les fusionne. Ce qui n'a pas été lu : le menu des fenêtres, le coût de la reconstruction d'une disposition complète, le mode lecture seule d'un gestionnaire d'onglets (son existence est constatée : le contenu y est désactivé sauf demande d'un onglet).

### 19.2 L'arbre de la scène

**Ce que la personne voit.** Une liste hiérarchique des objets du monde : le monde (ou chaque niveau), des **dossiers** (un dossier est avant tout un chemin porté par chaque acteur ; un registre de dossiers existe aussi pour leurs propriétés `[à vérifier]`), des **acteurs** rangés sous leur **parent d'attache**, et, selon le mode, des composants. Un acteur attaché à un autre apparaît **sous cet acteur** `[à vérifier : lu seulement par les règles de glisser-déposer et par la propagation du dossier au parentage]`. Des colonnes (libellé avec icône, visibilité, type, etc.), une zone de recherche (le filtre se lance **0,2 s après la dernière frappe**), une barre de filtres.

**Comment l'arbre se tient à jour.** Il ne se reconstruit pas à chaque événement : les événements du monde (acteur ajouté, déplacé dans la hiérarchie, retiré) sont mis dans une **file d'opérations** ; à chaque image, l'arbre en **traite tant qu'un budget de 5 ms n'est pas dépassé** (le temps est vérifié tous les **100 éléments**). Un **rafraîchissement complet** (changement de monde, réglage) vide l'arbre, recrée tout, conserve les dossiers sélectionnés et fait défiler jusqu'au premier élément sélectionné à la fin. Le **tri** attend que la file soit vide (sauf demande de tri intermédiaire) ; pendant une session de jeu, il n'a lieu qu'**une fois par seconde** au plus. À chaque tri, **l'état d'expansion de tous les éléments qui ont des enfants est réappliqué** (tous les parents sont dépliés de force tant qu'une recherche est saisie) et l'arbre demande un rafraîchissement (EDT-F50).

**Sélection.** Choisir dans l'arbre met à jour la sélection du monde : l'arbre calcule l'ensemble choisi (avec Ctrl, les acteurs déjà choisis mais **filtrés hors de l'arbre** sont conservés), applique les règles de groupe (désélectionner un groupe désélectionne ses membres), refuse de choisir un acteur « sous-racine » si sa racine est choisie, puis **remplace la sélection dans une transaction** (sauf dans un monde de jeu), ce qui **inscrit la sélection dans l'historique d'annulation** (EDT-F51). L'inverse (sélection par la vue 3D) marque l'arbre « à synchroniser » ; la synchronisation a lieu **une fois par image**, dans le tic de l'arbre.

**Double clic.** Sur un acteur : **cadrer la caméra sur la sélection dans toutes les vues** (pas seulement la vue active) ; avec Alt sur une instance de niveau : entrer ou sortir de son édition ; sur un dossier, si un réglage le demande `[à vérifier : défaut]` : le marquer « dossier courant » (les nouveaux acteurs y vont `[à vérifier]`), par une transaction, ou lever la marque s'il l'était.

**Glisser-déposer : ce que l'arbre accepte et refuse, avec une raison affichée.**

| On glisse | Sur | Résultat |
|---|---|---|
| un ou des acteurs | un autre acteur | **attacher** (« attacher à… ») ; si tous les acteurs glissés sont déjà ses enfants, **détacher** (le mot affiché change) |
| des acteurs | un dossier, le monde ou un niveau | les ranger dans ce dossier `[à vérifier : ce que devient l'attachement]` |
| des dossiers | un dossier, le monde ou un niveau de la même racine | déplacer |
| des dossiers | un acteur | refusé : « on ne peut pas attacher des dossiers à des acteurs » |
| des dossiers de racines différentes | | refusé |

Les raisons de refus d'un attachement, affichées pendant le survol : on ne peut pas attacher à soi-même ; un acteur sans composant racine ; un acteur dont l'un des deux est un solide du niveau (brosse) ; **un acteur statique sous un acteur mobile ou stationnaire** ; deux acteurs de **niveaux différents** ; de **groupes de contenu différents** ; de **couches de données externes différentes** ; **le parent ne peut pas devenir l'enfant de son descendant** ; l'enfant est un acteur enfant d'un composant ; une instance de niveau qui n'est pas en cours d'édition ; l'acteur ou l'un de ses parents refuse (chaque acteur peut refuser l'attache ou le détachement).

**Touches.** Renommer (F2) est une commande de l'arbre ; supprimer ne vaut que pour des dossiers dans certains modes (18.19) ; le reste de ce qui précède.

**Non lu.** Les colonnes (contrôle de source, épingle, visibilité, état non enregistré), la barre de filtres, les acteurs non chargés d'un monde partitionné, les composants, la personnalisation des colonnes.

### 19.3 Les manipulateurs

**Ce que la personne voit.** Le manipulateur de transformation est dessiné sur la sélection, **à taille d'écran constante**, dans la vue 3D. Cinq modes : **translation**, **translation avec rotation autour de Z**, **2D**, **rotation**, **échelle** ; un « aucun ». Quatre **repères** : monde, local, parent, explicite (donné par l'outil actif) ; **le mode échelle impose le repère local**, quel que soit le réglage (la personne ne peut pas mettre à l'échelle dans le repère du monde). Deux implémentations existent : un manipulateur historique (constantes de longueur et de rayon écrites dans le code, valeurs non lues) et le **nouveau manipulateur combiné**, actif par défaut dans le code (deux réglages « expérimental » et « manipulateur de transformation de l'éditeur » à vrai ; aucune configuration livrée ne les surcharge). Le nouveau est fait d'éléments de base (flèches, plans, arcs, cubes, cercles : axe par axe, plan par plan, uniforme `[à vérifier : poignées exactes]`) ; des réglages activent une boule de rotation, une rotation d'écran, le dessin des axes et un manipulateur combiné translation-rotation ; un réglage de taille (de −10 à 150, 0 par défaut) ; une **tolérance de saisie de 7 pixels** autour de chaque élément (minimum 1).

**Aimantation (valeurs par défaut lues dans la configuration de l'éditeur).**

| Aimantation | Active par défaut | Jeux de valeurs | Valeur active par défaut |
|---|:---:|---|---|
| Position (grille) | oui | 1, 5, 10, 50, 100, 500, 1 000, 5 000, 10 000 unités (ou puissances de deux : 1 à 8 192, option éteinte) | **10 unités** (rang 3, en comptant à partir de 1) |
| Rotation | oui | usuel : 5, 10, 15, 30, 45, 60, 90, 120 degrés ; ou divisions de 360 : 2,8125 ; 5,625 ; 11,25 ; 22,5 | **10 degrés** (jeu usuel, rang 2) |
| Échelle | oui | 10, 1, 0,5, 0,25, 0,125, 0,1, 0,0625, 0,03125 | **0,25** (rang 4) ; méthode additive (par fractions) ; l'ancienne méthode par pourcentage est éteinte |
| Sur les surfaces | valeur par défaut non relevée | | |
| Aux sommets | non | | distance 10 |
| Aux acteurs | non | | distance 100, échelle 1 |

Régler la taille de la grille **allume l'aimantation de position** si elle était éteinte (le code suppose qu'une personne qui règle la taille veut aimanter). Le manipulateur combiné aimante les déplacements **sur la grille du monde** (option), peut avoir des tailles de grille explicites, et chaque axe peut recevoir une fonction de contrainte personnalisée (un outil peut ainsi imposer sa propre aimantation). La position **absolue** (l'objet suit la souris, au lieu d'ajouter un delta) est active par défaut dans la configuration.

**Le geste.** Le glissement d'un axe est suivi par le client de la vue ; **Échap** l'annule ; le curseur change de forme (spec de l'interface § 18.4). Le manipulateur ne répond pas quand un autre mode d'édition capte la vue. La **transaction** du glissement (ouverture au premier mouvement, fermeture à la fin) n'a pas été lue `[à vérifier]` ; le flux A décrit le panneau de détails ; Alt-glisser pour cloner n'a pas été cherché `[à vérifier]`.

**Non lu.** Le tracé du manipulateur historique, la boule de rotation, la sélection du mode par la barre de la vue, les repères explicites, l'aimantation aux sommets.

### 19.4 Les vues multiples et la caméra

**Les dispositions.** La zone des vues contient une **disposition** parmi douze : une vue ; deux vues (côte à côte, l'une sous l'autre) ; trois vues (une grande à gauche, à droite, en haut, en bas) ; quatre vues (une grande à gauche, à droite, en haut, en bas) ; **quatre vues en grille 2 × 2**. Quand rien n'est enregistré, le code choisit **quatre vues en grille** `[à vérifier : ce qu'affiche le premier lancement d'un éditeur neuf]`. La disposition, son état « agrandi » et la vue agrandie sont enregistrés dans le fichier de réglages de l'utilisateur, par nom de disposition.

**Les types de vue.** Chaque case a un type : **perspective**, **orthogonale** (dessus, côté, face, et les trois vues opposées), **orthogonale libre**. Chaque vue a un mode de vue (éclairé, fil de fer…), des drapeaux d'affichage, ses modes de visualisation (tampons, éclairage global, géométrie virtualisée, ombres virtuelles, textures virtuelles, peau…), un champ de vision, une exposition, un plan lointain, un temps réel, des statistiques à l'écran, une barre d'outils complète ou non. **Tous ces réglages sont enregistrés par vue dans les réglages de l'utilisateur, par nom de vue ; la position de la caméra n'en fait pas partie.** À l'inverse, **un état de caméra par type de vue est enregistré dans le niveau lui-même** (propriété non transactionnelle) : ouvrir un niveau ramène la caméra où elle était à l'enregistrement (EDT-F54). Le **masque « caché dans la vue »** de chaque acteur est un entier de 64 bits : **au plus 64 vues** peuvent masquer indépendamment (EDT-F55).

**Naviguer (valeurs par défaut lues dans la configuration de l'éditeur).**

| Vue | Geste | Effet |
|---|---|---|
| Perspective | bouton gauche glissé | avancer ou reculer le long de l'axe horizontal de visée, et tourner (lacet) |
| Perspective | bouton droit glissé | tourner (lacet et tangage) ; sensibilité **0,2 degré par pixel** |
| Perspective | bouton du milieu glissé (ou gauche + droit) | panoramique : relatif à la caméra (milieu) ou dans le plan horizontal et la hauteur du monde (gauche + droit) |
| Perspective | molette | avancer ou reculer d'un pas (valeur : 18.4 de la spec de l'interface) |
| Perspective | bouton droit tenu | vol de caméra : les touches de déplacement (non relevées) déplacent ; la molette change la vitesse de 10 % par cran |
| Orthogonale | bouton droit glissé | panoramique ; le bouton gauche glissé déplace ce qui est saisi `[à vérifier : sans objet saisi]` |
| Orthogonale | les deux boutons glissés | zoom |
| Orthogonale | molette | zoom ×1,125 ou ÷1,125 par cran ; option : vers le curseur |

Inversions (axe vertical du regard, de l'orbite, du panoramique, du zoom) : toutes **éteintes** par défaut. L'orbite (Alt) et le vol (touches) n'ont pas été relevés touche par touche `[à vérifier]`. Un clic sans mouvement de plus de **4 pixels** reste un clic (sélection).

**La vitesse de caméra.** Une vitesse courante (1,0 par défaut), une plage absolue de **0,00001 à 10 000**, une plage de curseur de **0,33 à 32**, un seuil d'avertissement de vitesse faible à 0,01. La vitesse de la **molette** est un rang de 1 à 8 (5 par défaut) dans une table de huit valeurs : 0,033, 0,1, 0,33, 1, 3, 8, 16, 32 ; à ce rang **un cran avance donc de 3 × 32 = 96 unités**. La vitesse n'est pas mise à l'échelle de la distance à la scène par défaut (option éteinte).

**Cadrer.** « Cadrer la sélection » **déplace** la caméra vers la sélection en **0,25 s**, facilité cubique en sortie : seule la **position** est interpolée (la direction du regard ne change pas) ; la position est bornée dans un cube de grande taille. Le même geste existe dans l'arbre (double clic, 19.2) pour toutes les vues.

**Vues orthogonales liées.** Elles se mettent à jour ensemble quand l'une est zoomée ou déplacée `[à vérifier : détail]`.

**Non lu.** Signets de caméra, pilotage d'un acteur par la caméra, mode jeu dans la vue, orbite autour de la sélection (option éteinte), caméras épinglées.

### 19.5 Les raccourcis : commandes, contextes, accords

**Ce que la personne voit.** Chaque action de l'éditeur est une **commande** déclarée une fois (nom, libellé, description, type d'interface : bouton, bascule, choix exclusif) dans un **contexte** (une liste nommée : « éditeur de niveau », « vues de niveau », « vue d'éditeur »…). Un contexte a **un contexte parent** ; une commande peut avoir **deux accords** lus (un principal, un secondaire ; le nombre exact n'a pas été relevé `[à vérifier]`), chacun étant **une touche avec des modificateurs** (Ctrl, Alt, Maj, Commande) : **il n'y a pas d'enchaînement de plusieurs touches** `[à vérifier]`. Les menus et les barres d'outils affichent l'accord actif ; la personne peut en choisir un autre dans les préférences (18.4, 18.17).

**Comment une touche trouve sa commande.** Le gestionnaire cherche la commande liée à l'accord **dans le contexte demandé, puis dans son parent, et ainsi de suite**, puis, à défaut, dans **tous les contextes enfants** ; le premier trouvé est pris. Les liaisons de l'utilisateur **remplacent** les accords par défaut et sont écrites dans un **fichier de configuration d'utilisateur** sous forme d'une liste d'entrées structurées (contexte, nom de commande, rang de l'accord, modificateurs, touche) ; **un jeu d'accords défini par le projet** est lu des réglages de l'éditeur et **n'est jamais réécrit** (il peut être masqué par l'utilisateur) ; un ancien format de « gestes » est migré à la lecture. **Deux commandes qui déclarent le même accord par défaut dans un même contexte ou un contexte parent** : seul un **avertissement est écrit dans le journal** ; les deux restent déclarées, la première trouvée gagne (EDT-F56).

**Ce que la liste de commandes décide** : voir 18.19 (une commande trouvée sans action, une commande qui ne peut pas s'exécuter laisse passer). Le gestionnaire de raccourcis est la partie qui nomme ; la liste de commandes attachée à un panneau est celle qui exécute.

### 19.6 Créer, supprimer, parenter, dupliquer, coller, déposer : et leur annulation

Cette section décrit ce que fait l'éditeur, pas une architecture. Chaque opération est une **fonction de l'éditeur** appelée par une commande ; le mot « transaction » désigne l'historique d'annulation (flux A et sections 7 et 8).

**Créer un acteur par code ou par une commande.** L'éditeur refuse une classe **abstraite**, **non placable** ou **transitoire** (message au journal), et un niveau **verrouillé** (notification de 3 s). Il ouvre une transaction « ajouter un acteur » (qu'il **annule aussitôt** si l'objet n'est pas transactionnel : un aperçu, par exemple), **désélectionne tout**, crée l'acteur sans tenir compte des collisions (« toujours créer »), lui donne un **libellé unique** (le libellé par défaut avec un suffixe numérique), le **sélectionne**, vide son cache d'éclairage, signale son déplacement initial, rend visibles les calques qu'il porte.

**Déposer un asset dans la vue.** Pendant le glissement, la vue crée un **acteur d'aperçu** transitoire qui suit le curseur (recréé à chaque mouvement, marqué « transitoire » et « acteur d'aperçu » pour échapper à l'historique) ; au lâcher, la vue lance un tir de rayon sous le curseur : sur le **fond** (rien touché), sur un **acteur** (l'asset peut s'appliquer à lui : un matériau, une animation, un plan de montage ; chaque application est une transaction nommée), sur une **surface de solide du niveau**, ou sur le **manipulateur** ; sinon un acteur est créé. La position est le **point touché**, aimanté à la grille si l'aimantation est active ; **si rien n'est touché, l'acteur est placé devant la caméra** à une distance de **768 unités** (valeur de la configuration) en perspective, **0** en orthogonale ; la normale de la surface est mémorisée comme plan de placement ; l'effet sur l'orientation dépend de l'aimantation sur les surfaces `[à vérifier]` ; l'objet déposé est ensuite sélectionné, et ajouté à la liste « placés récemment ».

**Dupliquer, copier, couper, coller.** « Copier » exporte les acteurs choisis en **texte** dans le presse-papiers du système (§ 17.3 de l'interface) ; « coller » relit ce texte et **recrée** les acteurs par une fabrique d'import de texte, dans un niveau d'accueil, avec le drapeau « transactionnel » ; les copies sont **sélectionnées** (la sélection d'avant est remplacée), et reçoivent des libellés uniques. Un décalage peut être appliqué aux copies : **la taille de la grille de position sur les trois axes** si l'aimantation de position est active, **zéro sinon** (EDT-F53). Dupliquer relit le même texte sans passer par le presse-papiers `[à vérifier : la commande n'a pas été lue]`. Coller des composants sur l'acteur choisi existe. Un avertissement est donné si le niveau de destination est caché.

**Parenter (attacher à un parent).** L'éditeur vérifie d'abord les règles de 19.2 ; puis, dans une transaction « attacher des acteurs », il marque modifié l'enfant (c'est lui qui porte l'attachement) et, **sans** salir leurs fichiers, le nouveau parent et l'**ancien** parent ; il **détache** l'enfant de son ancien parent **en gardant sa transformation du monde**, puis l'attache au nouveau **en gardant sa transformation du monde** (la transformation relative est donc recalculée), et lui donne le **dossier du plus haut parent**, récursivement pour ses propres enfants. Une prise sur un support nommé du parent est possible. Une branche du code détache le parent s'il était attaché à l'enfant, mais la validation refuse ce cas avant : cette branche ne semble pas atteignable `[à vérifier]`. **Détacher la sélection** est une transaction « détacher des acteurs », transformation du monde gardée, dossier du plus haut parent restitué.

**Supprimer.** La commande de suppression supprime d'abord les **composants** choisis s'il y en a, sinon les **acteurs** choisis. Pour chaque acteur : (1) un acteur que l'éditeur ne laisse pas supprimer est sauté (un acteur d'aperçu est détruit sans demander) ; (2) si l'avertissement de références est actif, l'éditeur cherche **qui référence l'acteur** : le script de niveau, d'autres acteurs, des références souples (recherche lente, boîte de progression après 1 s), des acteurs de niveau de détail, des groupes ; **un acteur référencé demande une boîte de confirmation** avec la liste de ses références et une case « appliquer à tous les acteurs » (une boîte par acteur référencé sinon) ; (3) l'acteur est retiré de son groupe et des éditeurs d'asset ouverts, son fichier est marqué modifié, il est **désélectionné**, son niveau est marqué modifié (une seule fois), il est retiré de ses calques, puis **détruit**. À la fin, l'éditeur lance **un ramassage de mémoire synchrone** pour effacer les références pendantes, reconstruit les solides du niveau si nécessaire et redessine les vues ; il journalise le nombre d'acteurs supprimés et le temps (sans celui des boîtes de dialogue). La destruction elle-même marque l'acteur modifié (pour l'historique) mais ne détache pas explicitement ses enfants dans la fonction lue `[à vérifier : ce que deviennent les enfants d'un acteur supprimé]`. La transaction qui entoure la suppression est ouverte par la commande appelante `[à vérifier]` ; la fonction lue ne l'ouvre pas.

**Annuler ces opérations.** Annuler défait une transaction entière : l'acteur créé est retiré, l'acteur supprimé revient (il est restauré par l'historique des objets, spec § 7 et flux A), l'attachement est défait, la sélection d'avant revient (la sélection est dans l'historique, EDT-F51), le niveau reste marqué modifié selon INV-6. Les opérations sur des acteurs d'aperçu ou de jeu ne laissent aucune trace.

### 19.7 Ce que l'éditeur dessine dans la vue 3D

**Ce qui est dessiné par l'éditeur, en plus de la scène.**

- **Le contour de sélection.** Les objets choisis sont dessinés dans une **passe de maillages dédiée** qui écrit profondeur et **valeur de pochoir** (un indice par objet ; huit couleurs de contour possibles, dont l'emploi n'a pas été relevé) dans une cible à part, avec les maillages en géométrie virtualisée et les poils ; une bordure d'un pixel est effacée pour qu'un objet à demi hors de l'écran ait son contour. Une **passe d'écran** lit cette cible en croix de **cinq échantillons** (centre et quatre voisins en diagonale, plus épais qu'une croix droite) : un pixel est « contour » quand les indices de ses voisins diffèrent `[à vérifier : règle exacte]` ; la visibilité est jugée par comparaison de la profondeur du contour à celle de la scène avec un fondu d'une plage de **0,01** de profondeur normalisée ; le dessin d'un contour caché n'a pas été relu `[à vérifier]`. La couleur de sélection est celle du style de l'éditeur ; une couleur atténuée existe pour la sélection secondaire ; l'intensité de la surbrillance est réglable. Le contour **dépend de la luminance de l'interface** à grande plage (spec de l'interface § 18.2). Les nuanceurs de cette passe ne sont compilés que pour les plateformes de bureau.
- **La grille du sol.** Une grande surface qui **suit la caméra** (arrondie au pas de la tuile pour garder la précision), tracée par une matière chargée de façon synchrone au premier dessin et **masquée tant qu'elle compile**. Trois échelles de lignes superposées (la plus fine au mètre, deux plus larges), d'épaisseurs relatives **1, 3, 8** en perspective ; en vue orthogonale, l'épaisseur est **constante à l'écran** (calculée avec l'échelle de la vue). Des **points rouges** montrent la grille d'aimantation courante (leur espacement est la taille d'aimantation). Les axes sont teintés (rouge, vert, bleu) et **atténués en perspective** (ajout de 0,2 puis multiplication par 0,3). Valeurs d'opacité lues dans le code : grille 0,5 (perspective) et 0,15 (orthogonale), points d'aimantation 0,35 et 0,3 ; la couleur de base est un gris très sombre (0,6 × 0,11, en valeur linéaire). Le rayon de la surface est de **100 000 unités**, multiplié par la hauteur de la caméra divisée par 1 000 quand elle monte (l'illusion d'une grille infinie), et par l'inverse de l'échelle en orthogonale ; la grille ne répond à aucun clic (identifiant de pick à zéro). Un réglage choisit : grille éteinte, grille analytique (celle décrite ici) ou grille par texture.
- **Les icônes** (billboards) des acteurs sans géométrie visible (lumières, caméras, volumes, repères) : une image qui fait toujours face à la vue ; **taille par défaut 0,25 × le plus grand axe de l'échelle** de l'acteur (ou une fraction de l'écran, 0,25 % de la taille d'écran, si l'option « taille d'écran » est active, éteinte par défaut) ; un drapeau d'affichage de la vue les montre ou non.
- **Le manipulateur** (19.3), dessiné dans la même passe que la scène, avec ses propres identifiants de pick.
- **Les surcouches de survol** : un retour de survol de l'objet sous la souris existe, **éteint par défaut**.

**Le pick.** Le flux D décrit la carte d'identifiants ; ici, seule la priorité : le manipulateur, puis les éléments de l'éditeur, puis la scène `[à vérifier : ordre exact]`.

**Coûts (lecture).** La passe de contour est une passe de maillages **par vue et par image redessinée**, avec une cible de profondeur-pochoir de la taille de la vue, une cible de couleur à échantillons multiples le cas échéant, et une passe d'écran en croix de cinq échantillons. Elle ne coûte rien sans sélection `[à vérifier : passe sautée si rien n'est choisi]`. La grille est un seul quad avec un nuancier analytique (aucune géométrie de lignes).

### 19.8 Le catalogue de l'inspecteur

**Ce que la personne voit.** Le panneau de détails (flux A) dessine pour chaque propriété un **éditeur choisi par le type** et par des **métadonnées** de la propriété. Ce qui suit est ce qui a été lu ; les éditeurs de structures, d'objets, de couleurs, de vecteurs et de transformations n'ont pas été relus en détail `[à vérifier]`.

**Le nombre.** Une propriété numérique (entiers de 8 à 64 bits signés et non signés, flottants, doubles) est un **champ de nombre** (18.1 de la spec) qui peut aussi être **glissé** (curseur) si une plage d'interface est donnée. Les métadonnées lues :

| Métadonnée | Effet |
|---|---|
| plage dure (minimum, maximum) | la valeur saisie ou glissée est **bornée** ; un minimum supérieur ou égal au maximum écrit un avertissement |
| plage d'interface | bornes du curseur de glissement ; **sans elle, la plage dure sert au curseur** ; la plage d'interface est **intersectée** avec la plage dure |
| exposant de curseur | non linéarité du curseur : 1 (linéaire) par défaut |
| pas (delta) | incrément ; **s'il manque et que la sensibilité linéaire est donnée, le pas vaut 1** |
| sensibilité linéaire | entier ; sans valeur, le curseur garde son comportement par défaut ; avec une valeur, il glisse en mode linéaire `[à vérifier : sens exact]` |
| pas de molette | pas d'un cran de molette sur le champ ; sinon celui du champ |
| unités (pour affichage) | l'unité est **déduite** si l'affichage des unités est actif dans les réglages de l'utilisateur ; l'affichage choisit l'unité qui convient le mieux à la valeur |
| unités forcées | l'unité est **toujours** celle-ci, quel que soit le réglage |
| chiffres décimaux maximum | nombre maximal de chiffres après la virgule affichés |
| pas de curseur | supprime le glissement |

Les métadonnées d'**instance** passent **avant** celles de la classe. Largeur désirée du champ : **125 unités** (**75** pour un octet simple, jusqu'à **400** pour un masque de bits). Un **masque de bits** est un éditeur de cases (une case par valeur d'une énumération nommée, certaines pouvant être cachées).

**Les conditions d'édition.** Une propriété peut dépendre d'une **expression** écrite dans ses métadonnées : opérateurs d'égalité et de comparaison (==, !=, <, <=, >, >=), et, ou, **addition**, valeurs booléennes, nombres, **pointeur nul** et un « indice absent » `[à vérifier : valeurs d'énumération, soustraction, négation]` ; les opérandes peuvent désigner d'autres propriétés du même objet. Quand la condition est fausse, la propriété est **grisée** ; une variante peut **cacher** la propriété `[à vérifier : nom et comportement]`. Une propriété booléenne peut être **intégrée comme case à cocher devant** une autre (le « bascule en ligne ») ; un réglage de compatibilité montre cette case même quand la propriété de condition n'est pas déclarée ainsi. L'expression est **une chaîne analysée à l'affichage** (EDT-F57).

**Les catégories.** Chaque propriété appartient à une catégorie ; une catégorie est un groupe repliable ; des propriétés peuvent être **avancées** (rangées dans une zone repliée à part) ; une classe peut déclarer toutes ses propriétés avancées sauf celles marquées simples. L'ordre, le tri et les sous-catégories n'ont pas été relus.

**Les tableaux.** Un tableau montre ses éléments, un bouton « ajouter » et « vider » **si sa taille n'est pas fixe** ; pour **chaque élément** : insérer, supprimer, dupliquer (dupliquer est retiré si la propriété le refuse). **Les boutons par élément n'existent qu'en sélection simple** (un seul objet) et sont retirés si la taille est fixe ; « ajouter » et « vider » ne dépendent que de la taille fixe d'après la lecture `[à vérifier]`.

**Plusieurs objets sélectionnés.** Le panneau montre les propriétés **communes** ; quand les valeurs diffèrent, le champ affiche « Plusieurs valeurs » ; saisir une valeur l'écrit **dans tous**. **Le glissement est désactivé** (le curseur n'apparaît qu'en sélection simple) et la molette aussi, et les boutons par élément d'un tableau disparaissent (EDT-F58). Une propriété en lecture seule refuse l'écriture. La comparaison des valeurs entre objets passe par une lecture des adresses de la propriété ; la méthode exacte (binaire ou texte) n'a pas été relue `[à vérifier]`.

### 19.9 Le document de scène

**Ce qu'est un document.** Un niveau est un **paquet** (un fichier) qui contient le monde ; ses sous-niveaux sont d'autres paquets ; en mode « un fichier par acteur », chaque acteur est **son propre paquet** (« externe »). Chaque paquet porte **un drapeau modifié** : levé par les marquages de modification (flux A), baissé par l'enregistrement, relevé après une annulation selon INV-6. L'**état modifié** est donc **par paquet**, pas par document ; la fenêtre affiche le nom du niveau en titre.

**Enregistrer.** La commande enregistre le niveau courant ; elle fait partie du dernier recours global (18.19) ; un niveau neuf n'a **pas de nom** et demande « Enregistrer sous » ; l'enregistrement se fait **sur le fil principal**, avec une **boîte de progression**, et sérialise tout le monde ; sa durée est écrite dans le journal. Le contrôle de source (extraction avant écriture, fichier en lecture seule) n'a pas été relu `[à vérifier]`. Une opération « tout enregistrer » enregistre tous les paquets modifiés.

**L'enregistrement automatique.** Valeurs par défaut lues dans la configuration de l'utilisateur : **activé**, niveaux **oui**, contenu **oui**, **toutes les 10 minutes** (minimum 1), après **15 secondes** sans interaction (minimum 15), avec un **compte à rebours d'avertissement de 10 secondes** (zéro au minimum ; le curseur va jusqu'à 20), en **10 copies tournantes** au plus (l'indice est incrémenté modulo le nombre de copies : la plus ancienne est écrasée). Méthode par défaut (code) : **sauvegarde et restauration**, qui écrit des **copies séparées** dans un dossier dédié (un fichier de restauration liste les paquets modifiés, mis à jour quand la liste change) pour proposer une reprise **après un plantage** ; l'autre méthode (marquée expérimentale) **sauvegarde sur place** après avoir fait une copie de l'ancien fichier. L'enregistrement automatique n'a lieu **que si rien d'autre ne se passe** : aucune tâche lente, aucune session de jeu, aucun menu ouvert, aucune souris capturée, aucun glisser-déposer, aucune interaction depuis moins de 15 s, ni compilation de nuanceurs ou d'assets, ni lecture d'une séquence, ni import, ni mode d'édition qui s'y oppose, ni test automatique ; sinon il **attend** `[à vérifier : réessai]`. Avant d'enregistrer un niveau, l'éditeur lance **un ramassage de mémoire complet** ; après, le paquet **reste marqué modifié** (l'enregistrement automatique n'est pas un enregistrement). Un échec **interrompt** l'enregistrement automatique et retarde le suivant (EDT-F59).

**À la fermeture et à la restauration.** La fermeture propose d'enregistrer les paquets modifiés (annulable, 18.12). Au redémarrage, un réglage dit si les **onglets d'assets ouverts** sont rouverts : « toujours demander » par défaut (valeur du code ; aucune surcharge cherchée). La restauration après plantage lit le fichier de restauration `[à vérifier : non lu]`.

### 19.10 Le mode sans fenêtre

**Ce qui est lu.** Un processus de l'éditeur lancé pour **exécuter un travail** (un commandlet : import, cuisson, vérification, script) choisit son mode par une option qui le nomme ou, selon la construction, par le premier mot non-option de la ligne de commande (un mot qui se termine par « Commandlet » est cherché comme un travail). Dans ce mode : **aucune application d'interface** n'est créée (ni fenêtre, ni rendu d'interface) `[à vérifier : construction éditeur]` ; le **rendu** et l'**audio** sont **coupés** sauf option explicite ; le journal sort sur la **sortie standard** ; le travail est **une fonction principale** appelée une fois `[à vérifier : aucune boucle d'images]` ; on peut aussi lancer un commandlet **depuis la console d'un éditeur ouvert**. Le démarrage charge néanmoins **un large ensemble de modules de l'éditeur** (matière, animations, outils de temps…) `[à vérifier : liste]`, le registre d'assets, la localisation (EDT-F60). Une option **sans surveillance** existe et change le comportement de plusieurs chemins du démarrage ; la liste exacte, et son effet sur chaque boîte de dialogue, n'ont pas été relus `[à vérifier]`. Un mode « RHI nul » (un éditeur normal sans carte graphique) existe : l'application d'interface est créée avec un rendu d'interface nul.

**Ce que la personne en obtient.** Tout ce qui est exposé par code ou par script peut tourner sans fenêtre : créer, ouvrir et enregistrer un niveau, lire et changer la sélection, régler la caméra d'une vue, supprimer, dupliquer et créer des acteurs, jouer ou arrêter une session. Les commandes qui n'existent que comme action d'interface (la disposition, les manipulateurs, le glisser-déposer d'asset, les menus) ne tournent pas sans interface.

**Non lu.** Le module de script (Python), les commandlets de cuisson, la liste exacte des modules chargés, l'effet de l'option sans surveillance sur chaque boîte de dialogue, le mode serveur.

### 19.11 Défauts, exigences et questions des sections 19.1 à 19.10

**Défauts.**

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|---|---|---|---|:---:|:---:|
| EDT-F47 | L'aperçu d'un onglet qu'on glisse est une **fenêtre native** de plus | Une fenêtre-fantôme est créée au début de chaque glissement, déplacée et redimensionnée à chaque mouvement ; certaines plateformes ne peuvent pas détruire une fenêtre pendant un glissement, la zone d'origine est donc cachée et détruite après | Un coût de fenêtre native par glissement ; transparence par pixel requise (cas particulier macOS dans le code) ; clignotement et latence possibles sur un grand écran | D15 | basse `[à vérifier]` |
| EDT-F48 | Une nouvelle version de la disposition **jette** la disposition de l'utilisateur | Le nom porte la version ; absent, les anciennes clés sont supprimées et le défaut est utilisé ; l'enregistrement est différé de 5 s | L'utilisateur perd sa disposition à chaque changement de version, sans migration ; une fermeture brutale dans les 5 s perd le dernier changement | hors liste | moyenne |
| EDT-F49 | La nouvelle pile prend **le même poids** que la pile visée | La nouvelle pile reçoit le poids de la pile fendue et s'insère à côté | La prévisualisation montre la moitié du nœud visé ; si les poids sont rapportés à leur somme, **les voisines rétrécissent** au lieu que la pile visée se partage en deux `[à vérifier : normalisation]` | hors liste | basse `[à vérifier]` |
| EDT-F50 | L'arbre de la scène **réapplique l'expansion de tous les éléments** à chaque tri | La boucle de tri parcourt tous les éléments et fixe l'expansion de ceux qui ont des enfants, puis demande un rafraîchissement | Coût proportionnel au nombre d'acteurs à chaque tri (après chaque rafraîchissement, une fois par seconde en jeu) ; un monde de dizaines de milliers d'acteurs coûte à chaque ajout | D16 | moyenne `[à vérifier : mesure]` |
| EDT-F51 | **Chaque changement de sélection par l'arbre est une transaction** | La sélection est remplacée dans une transaction nommée « cliquer sur des acteurs » (sauf en jeu) | L'historique se remplit de pas de sélection ; annuler défait d'abord une sélection avant l'édition ; le budget de 256 Mo de l'historique s'use `[à vérifier : la voie de la vue 3D]` | hors liste | basse |
| EDT-F52 | **Supprimer lance un ramassage de mémoire complet et synchrone** | À la fin de la suppression, la mémoire est ramassée sur le fil de jeu pour effacer les références pendantes | Chaque suppression, même d'un seul acteur, **bloque l'éditeur** le temps d'un ramassage complet ; avec des références, une boîte de dialogue **par acteur** et une recherche de références souples lente | D1, D2 | haute |
| EDT-F53 | **Coller et dupliquer sans aimantation superposent les copies** | Le décalage vaut la taille de la grille si l'aimantation de position est active, zéro sinon | Désactiver l'aimantation donne des copies **exactement au même endroit** ; la copie passe par un export en texte de tout l'acteur (lent, perd ce que le texte ne dit pas) | D16 | moyenne |
| EDT-F54 | **La caméra de l'utilisateur est écrite dans le fichier du niveau** | Un état de vue par type est un champ du monde (non transactionnel) | Le fichier d'un niveau partagé change à chaque enregistrement même si seul l'angle de vue a changé (conflits de versionnage) ; deux personnes sur un niveau se disputent la caméra `[à vérifier : le niveau est-il marqué modifié par un simple déplacement de caméra ?]` | hors liste | moyenne |
| EDT-F55 | Au plus **64 vues** peuvent cacher un acteur | Le masque « caché dans la vue » est un entier de 64 bits ; l'indice de la vue est son numéro | Une limite dure que rien ne contrôle `[à vérifier : le cas de plus de 64 vues]` | hors liste | basse |
| EDT-F56 | Deux commandes peuvent avoir **le même accord par défaut** sans erreur | Seul un avertissement du journal ; la recherche prend le premier contexte trouvé (18.19, EDT-F46) | Un raccourci peut agir sur autre chose que ce qu'annonce le menu | hors liste | basse |
| EDT-F57 | Les **conditions d'édition** sont des chaînes analysées à l'affichage | Une expression de texte dans une métadonnée, interprétée au dessin | Une faute de frappe n'est vue qu'à l'exécution (avertissement) ; aucune garantie de type | D5 | basse |
| EDT-F58 | En **sélection multiple**, plus de glissement, de molette ni de boutons par élément de tableau | Le champ n'autorise le glissement que pour un seul objet ; les boutons par élément n'existent qu'en sélection simple | Éditer des valeurs relatives sur plusieurs objets (déplacer tous de 5 unités) n'est pas possible dans le panneau | hors liste | basse |
| EDT-F59 | **L'enregistrement automatique bloque le fil principal** et ramasse la mémoire avant | L'écriture est synchrone avec une boîte de progression modale ; un ramassage complet précède l'enregistrement d'un niveau | Un gros niveau fige l'éditeur à chaque intervalle (toutes les 10 minutes par défaut) ; seul le délai d'inactivité de 15 s protège la personne | D2, D15 | haute |
| EDT-F60 | Un **travail sans fenêtre charge tout l'éditeur** | Les modules d'éditeur sont chargés même en commandlet ; pas de boucle d'images | Un démarrage de plusieurs secondes pour un petit travail `[à vérifier : mesure]` ; aucune partie de l'éditeur n'est utilisable seule | D14 | moyenne `[à vérifier]` |

Raison du « hors liste » : aucun défaut de D1–D16 ne porte sur la disposition persistée, la caméra dans le document ou les accords en conflit.

**Exigences pour le design** (à la suite de EX-51 ; demandes tirées de ce que fait Unreal, au moins aussi bien, à peser avec les règles écrites du mainteneur)

- EX-52 : une fenêtre est une arborescence de séparateurs et de piles d'onglets ; chaque nœud a un poids relatif et un minimum ; les quatre rôles d'onglet (majeur, panneau, document, nomade) décident où chacun peut aller (19.1).
- EX-53 : un onglet qu'on glisse a trois cibles : la bande (insertion), le bord d'un nœud (nouvelle pile de ce côté, zone de 30 % bornée à 5 et 150 unités, découpée par les diagonales) et le vide (nouvelle fenêtre) ; l'aperçu montre la moitié visée en 0,1 s ; les valeurs sont des réglages.
- EX-54 : fermer le dernier onglet d'une pile retire la pile ; les séparateurs vides ou à un enfant sont aplatis ; une zone vide ferme sa fenêtre ; rien n'est supprimé pendant un glissement si la plateforme ne le permet pas.
- EX-55 : la disposition s'enregistre à chaque changement avec un retard borné (5 s par défaut, réarmé) **et** à la fermeture ; une disposition d'une version plus ancienne est **migrée ou conservée**, jamais jetée sans prévenir (EDT-F48) ; une disposition invalide retombe sur la disposition par défaut avec un message.
- EX-56 : la disposition par défaut de l'éditeur de la scène suit celle de 19.1 (vue au centre, arbre en haut à droite, détails en bas à droite, contenu et journal en bas) ; chaque emplacement d'extension a un identifiant stable.
- EX-57 : l'arbre de la scène suit une file d'opérations traitée par un budget de temps par image (5 ms, vérifié tous les 100 éléments, réglages) et un tri qui n'a lieu que file vide, au plus une fois par seconde en jeu ; la mise à jour d'un élément ne redéveloppe pas les autres (EDT-F50).
- EX-58 : le glisser-déposer de l'arbre dit **pourquoi** il refuse (les raisons de 19.2) et change le verbe quand le résultat serait un détachement.
- EX-59 : la sélection est un état de l'éditeur, partagé par l'arbre, la vue et les détails ; la sélection par l'arbre et la sélection par la vue se synchronisent à une cadence d'une fois par image ; que la sélection soit ou non dans l'historique d'annulation est la question Q-44.
- EX-60 : cinq modes de manipulateur (translation, translation avec rotation, 2D, rotation, échelle) ; quatre repères (monde, local, parent, explicite) ; l'échelle impose le repère local ; la taille du manipulateur est constante à l'écran et réglable ; la tolérance de saisie est de 7 pixels au moins.
- EX-61 : aimantation en trois familles (position, rotation, échelle), actives par défaut, avec les jeux de valeurs et les valeurs de départ de 19.3 (10 unités, 10 degrés, 0,25) ; régler la taille allume l'aimantation ; chaque jeu de valeurs et chaque valeur sont des réglages.
- EX-62 : douze dispositions de vues au moins (une, deux, trois, quatre, avec leurs variantes) ; par vue : type (perspective, orthogonale ×6, libre), mode, drapeaux, champ de vision, exposition, temps réel, statistiques ; enregistrés dans les réglages de l'utilisateur ; **la position de la caméra n'est pas dans le fichier de la scène partagé** par défaut (EDT-F54 ; Q-45).
- EX-63 : navigation au moins aussi riche que 19.4 : regard, panoramique, avance, zoom orthogonal, vol, orbite ; vitesse de caméra avec plage absolue large (de 10⁻⁵ à 10⁴), plage de curseur, rang de molette ; cadrer en 0,25 s en interpolant la position ; tout est un réglage.
- EX-64 : toute commande est déclarée une fois (nom, libellé, description, type) dans un contexte ; un contexte a un parent ; jusqu'à deux accords par commande ; les liaisons de l'utilisateur et celles du projet sont distinctes et seules les premières sont réécrites ; **un conflit d'accords par défaut est une erreur au démarrage ou aux tests**, pas un simple avertissement (EDT-F56).
- EX-65 : créer un acteur refuse les classes abstraites, non placables et transitoires, et un niveau verrouillé, avec une raison ; il est une transaction ; il donne un libellé unique ; il le sélectionne ; il ne bloque pas.
- EX-66 : déposer un asset dans la vue montre un aperçu pendant le glissement qui n'entre pas dans l'historique, place l'objet au point touché (aimanté si l'aimantation est active) ou devant la caméra à 768 unités en perspective, et s'applique à l'acteur visé quand l'asset s'y prête (matériau, animation).
- EX-67 : coller et dupliquer sélectionnent les copies, leur donnent des libellés uniques, et appliquent un décalage **toujours** non nul (Q-46) ; la copie ne passe pas par un texte que seul un humain lirait.
- EX-68 : parenter garde la transformation du monde de l'enfant, valide les huit règles de 19.2 avant d'agir (elles servent aussi à l'arbre pour l'aperçu), est une transaction et **ne salit pas** le fichier du nouveau parent.
- EX-69 : supprimer ne bloque jamais l'éditeur : pas de ramassage de mémoire synchrone par suppression ; la recherche de références ne bloque pas la vue ; une seule boîte de confirmation pour toute la sélection (avec la liste de tout ce qui référence), pas une par acteur ; l'annulation rend tout (EDT-F52).
- EX-70 : l'éditeur dessine dans la vue : contour de sélection (huit couleurs au moins, contour caché plus faible, bordure d'un pixel gérée), grille du sol à trois échelles (fine au mètre, épaisseurs 1, 3, 8 ; opacités 0,5 et 0,15 ; points d'aimantation) tracée par une surface qui suit la caméra sans géométrie de lignes, icônes d'acteurs, manipulateur ; **rien de cela n'est dessiné ni calculé quand rien n'est choisi ou que la vue n'a pas changé** ; la grille n'est pas pickable.
- EX-71 : l'inspecteur choisit un éditeur par type et par métadonnée ; les métadonnées numériques sont celles de 19.8 (plage dure, plage d'interface, exposant, pas, sensibilité, pas de molette, unités, unités forcées, chiffres) ; une métadonnée d'instance prime sur celle du type ; les conditions d'édition sont des expressions **vérifiées à la construction** (EDT-F57).
- EX-72 : en sélection multiple, le panneau montre les propriétés communes, « plusieurs valeurs » quand elles diffèrent, écrit dans tous quand on saisit ; il offre **un glissement relatif** (ajouter un delta à chacun) là où Unreal l'interdit (EDT-F58).
- EX-73 : l'état modifié d'un document est consultable par document (et par fichier externe) ; enregistrer est atomique (fichier temporaire puis remplacement) et affiche sa progression sans bloquer la fenêtre ; un niveau neuf demande un nom.
- EX-74 : l'enregistrement automatique écrit des copies séparées, tournantes (10 par défaut), ne s'exécute que dans un état calme (aucune tâche lente, jeu, menu, capture de souris, glisser-déposer, interaction récente de 15 s, compilation), n'interrompt pas la personne (EDT-F59), laisse le document modifié, et propose la reprise après un plantage ; chaque valeur est un réglage.
- EX-75 : un travail sans fenêtre n'ouvre aucune interface ni rendu, sort le journal sur la sortie standard, est une fonction exécutée une fois, peut s'enchaîner depuis la console d'un éditeur ouvert, et **ne charge que ce dont il a besoin** (EDT-F60) ; l'option sans surveillance supprime tout dialogue bloquant.
- EX-76 : toute action de 19.1 à 19.10 est une commande enregistrée pilotable depuis un terminal, MCP et UTCP (règle 3) : ouvrir, fermer, déplacer un onglet, enregistrer, charger, réinitialiser la disposition ; sélectionner, parenter, supprimer ; régler la caméra, l'aimantation, le manipulateur ; lier un accord ; enregistrer, enregistrer automatiquement, restaurer.

**Questions pour le design** (à la suite de Q-43)

- Q-44 : le changement de sélection doit-il être dans l'historique d'annulation (Unreal : oui pour l'arbre) ?
  Tranchée : DEC-291 — un changement de sélection n'entre pas dans l'historique d'annulation.
- Q-45 : la position de la caméra de chaque vue est-elle enregistrée dans le fichier de la scène (Unreal : oui, un état par type de vue) ou dans les réglages de l'utilisateur ?
  Tranchée : DEC-291 — la caméra de chaque vue est enregistrée dans les réglages de l'utilisateur, jamais dans le fichier de scène.
- Q-46 : coller ou dupliquer avec l'aimantation éteinte doit-il décaler les copies (Unreal : non, zéro) ?
  Tranchée : DEC-291 — les copies sont toujours décalées d'un petit écart visible.
- Q-47 : une disposition d'une version plus ancienne doit-elle être migrée, conservée, ou remplacée par le défaut (Unreal : remplacée, avec avertissement) ?
  Tranchée : DEC-291 — une disposition ancienne est migrée ou, à défaut, gardée avec un message ; elle n'est jamais remplacée.
- Q-48 : la première ouverture d'une scène affiche-t-elle une vue ou quatre (Unreal : quatre dans le code quand rien n'est enregistré ; ce que montre un premier lancement n'est pas observé `[à vérifier]`) ?
  Tranchée : DEC-291 — une scène neuve s'ouvre sur une seule vue en perspective.
- Q-49 : les valeurs par défaut d'aimantation (10 unités, 10 degrés, 0,25) sont-elles reprises telles quelles ? Les unités du moteur ne sont pas celles d'Unreal (centimètres) : la grille doit-elle être en mètres ?
  Tranchée : DEC-291 — la grille est en mètres, avec un pas de départ de 0,1 m.
- Q-50 : l'enregistrement automatique par défaut (activé, toutes les 10 minutes, 10 copies) est-il repris ?
- Q-51 : un acteur supprimé emporte-t-il ses enfants, ou les détache-t-il ? (Unreal : lu en 20.7, il les détache en gardant leur place ; la question de choix reste en Q-56.)

**Actions et états pilotables des sections 19.1 à 19.10**

| Action ou état | Nature | Canal dans Unreal | Pilotable sans interface graphique ? | Remarque |
|---|---|---|:---:|---|
| Ouvrir, fermer un onglet par identifiant | action | menu des fenêtres, code | non `[à vérifier]` | aucune commande par nom lue |
| Enregistrer, charger, réinitialiser une disposition | action | menu des fenêtres, code | non `[à vérifier]` | |
| Version et nom de la disposition | lecture | code | non | |
| Délai d'enregistrement de la disposition | réglage | code (5 s écrit en dur) | non | non réglable |
| Régler tailles d'aimantation, mode du manipulateur, repère | action | barre de la vue, raccourcis, réglages, code | partiel | |
| Régler la caméra d'une vue (position, direction, champ de vision), la mettre en temps réel, la piloter | action | interface de script de l'éditeur (sous-système de l'éditeur de niveau), console pour des réglages | oui, par script | |
| Lister les vues, la vue active | lecture | interface de script | oui, par script | |
| Créer un niveau, le charger, l'enregistrer, tout enregistrer, changer de niveau courant | action | interface de script, console | oui, par script | |
| Lire et modifier la sélection | action | interface de script (ensemble de sélection) | oui, par script | |
| Créer, supprimer, dupliquer, déplacer, parenter des acteurs | action | interface de script, commandes d'éditeur | oui, par script `[à vérifier : couverture]` | |
| Supprimer un dossier d'acteurs | action | interface de script | oui | |
| Lier un accord à une commande, par contexte | réglage | éditeur de raccourcis, fichier de configuration | partiel | 19.5 |
| Activer, régler l'enregistrement automatique | réglage | préférences, fichier de configuration | partiel | |
| Forcer un enregistrement automatique | action | code | non | |
| Lancer un travail sans fenêtre | action | ligne de commande, console d'un éditeur ouvert | oui | 19.10 |
| Lire les propriétés d'un objet, les modifier avec annulation | action et lecture | interface de script, code | partiel | métadonnées lisibles par la réflexion |

Trou à ne pas reproduire : les onglets et la disposition, le contour et la grille, les accords et l'enregistrement automatique n'ont pas de commande nommée ; une disposition ne se pilote que par la souris.

## 20. Lectures du 5 décembre 2026 (suite) : tracé du manipulateur, orbite, vol et signets, colonnes et filtres de l'arbre, structures de l'inspecteur, ouverture d'un niveau, contrôle de source, restauration, mode sans fenêtre, enfants d'un acteur supprimé (DEC-290)

Deuxième passage de la même journée sur le comportement de l'éditeur de niveau. Méthode : source lu seulement, rien lancé ; repères dans la trace locale, entrées L20-n. Les numéros continuent ceux de la section 19 (défauts à partir d'EDT-F61, exigences à partir d'EX-77, questions à partir de Q-52). Les éditeurs d'assets spécialisés et l'extensibilité restent pour P8 (§ 15).

### 20.1 Le manipulateur : tracé, survol et transaction du glissement

Il existe **deux manipulateurs** dans l'éditeur lu. Le **nouveau**, actif par défaut pour déplacer, tourner et mettre à l'échelle, est bâti sur une boîte à outils d'interaction (éléments dessinés et zones de test) ; l'**ancien** reste pour deux modes (déplacer et tourner autour de l'axe vertical ; deux dimensions) et pour les cas où le nouveau est refusé. Le comportement qui compte pour la personne est le même.

**Tracé de l'ancien manipulateur** (valeurs lues, unités de l'ancien moteur, ici des unités d'écran avant mise à l'échelle) :
- **Taille constante à l'écran.** Le manipulateur est mis à l'échelle par la distance à la caméra, la largeur de la vue et le champ de vision : il garde la même taille en pixels, de près comme de loin. Un réglage (de −10 à +150, 0 par défaut) agrandit ou rétrécit l'ensemble.
- **Déplacement.** Trois flèches : un cylindre de rayon 1,2 et de longueur 35 (moins un décalage), terminé par un **cône** (déplacement) ou un **cube** (échelle) ; trois **poignées de plan** en forme de petit coin (décalé de 7 dans les deux axes, taille 12) pour déplacer sur deux axes à la fois ; une **boule de déplacement dans le plan de l'écran** de rayon 4 au centre.
- **Rotation.** Trois anneaux (rayons 48 à 56, 24 côtés ; l'anneau extérieur grossi de 25 %), une sphère de rotation libre (« boule ») au centre dont la couleur est translucide, un anneau d'écran ; pendant la rotation, un **arc plein** montre l'angle parcouru, avec des repères d'aimantation et un texte d'angle placé à 75 de rayon.
- **Axes affichés.** En perspective, ou en repère local, ou dans les vues orthogonales, un axe **perpendiculaire à la vue** n'est pas tracé : on ne dessine que les axes qui ont un sens à l'écran. Un manipulateur peut être **grisé** (une sélection verrouillée en mouvement) : il se dessine mais ne répond plus.
- **Couleurs.** Les trois axes ont les couleurs d'axes du moteur (rouge, vert, bleu en foncé), le plan XY jaune, l'écran gris clair ; **l'axe survolé ou saisi prend une couleur unique** (jaune, orange chaud pour le nouveau manipulateur au survol : 1,0 ; 0,55 ; 0,02 ; jaune pour l'interaction). Les parties non actives sont **assombries** pendant un geste (opacité 0,7 noire). Les contours s'épaississent d'un facteur 1,5 au survol.
- **Zone de saisie.** Les parties se sélectionnent par **zone de test en pixels** (quinze pixels par défaut) : un trait fin se saisit sans viser au pixel.
- **Étiquette de valeur** pendant le glissement : texte de 20 de haut sur fond noir à 65 %.
- **Autres réglages lus** : un multiplicateur de taille des poignées (1), le décalage des poignées de plan (50), l'épaisseur minimale de ligne (1), le curseur affiché au survol (croix à quatre flèches) et pendant le geste (main fermée).

**Transaction du glissement.** Un glissement est **une seule entrée** de l'historique d'annulation : la transaction s'ouvre à l'appui et se ferme au relâchement, avec le mode de transformation courant (déplacer, tourner, mettre à l'échelle) pour libellé. Pendant le geste, les objets suivent la souris en direct ; leurs changements sont regroupés dans cette transaction. Quatre issues :
- **Relâchement** : la transaction est validée ; les aides d'aimantation (repères de grille) sont effacées.
- **Échap** pendant le glissement : la transaction est **annulée** (les objets reviennent à leur état de départ) et le geste se termine.
- **Fin forcée du geste** (perte de capture, changement de mode) : traité comme un relâchement : validé, non annulé.
- **Alt + glissement** : si la sélection est duplicable, la transaction en cours est fermée, une **autre** s'ouvre (« dupliquer et transformer ») et les copies sont créées **avant** le mouvement, puis sélectionnées ; le déplacement porte donc sur les copies. Si l'on appuie **sur Alt pendant** un glissement, une copie est créée à la position d'origine et **n'est pas sélectionnée** (transaction « déposer une copie »). Un visualiseur de composant actif peut garder Alt pour lui.
- **Flèches du clavier** : tant que le manipulateur a la main, elles **poussent** la sélection d'un pixel d'écran dans la direction de la flèche (pour la rotation, le sens est échangé) : première répétition au bout de 0,2 s, puis toutes les 0,1 s ; l'ensemble forme une transaction, fermée au relâchement des touches.
- **Manipulation indirecte** : Ctrl + bouton gauche, milieu ou droit saisit l'axe X, Y ou Z sans viser le manipulateur ; Alt + bouton milieu n'est pas capté (il est à la caméra).

**Aimantation pendant le glissement** : celle de § 19.3 (grille, angle, échelle, aimantation aux surfaces) s'applique au **delta** du glissement ; en repère local, le delta est ramené dans le repère de l'objet avant d'être arrondi.

### 20.2 L'orbite, le vol, les signets

**Orbite.** Alt + bouton gauche (sans Ctrl ni Maj, et pas pendant un geste du manipulateur) fait **tourner la caméra autour d'un point** (le point regardé : celui qui est en avant de la caméra à la distance de l'orbite, ou le centre de la sélection si un réglage « orbiter autour de la sélection » est actif, éteint par défaut). Alt + bouton milieu **translate** la caméra dans le plan de l'écran (le réglage d'inversion existe, éteint par défaut). Alt + bouton droit, ou Alt + gauche + milieu, **avance ou recule** vers le point regardé, sans jamais le dépasser. Une variante « ancienne » (touches U et L tenues) existe et est éteinte. Un réglage met la vitesse à l'échelle de la **distance au point regardé** (borné à mille), éteint par défaut.

**Vol.** Quand un bouton de la souris est tenu (gauche, milieu ou droit) **sans** Alt, Ctrl ni (par défaut) Maj, et qu'aucun manipulateur n'est saisi, la vue passe en **vol à la souris** : la souris tourne la caméra (lacet et tangage), les touches déplacent. Par défaut (réglage), les touches de déplacement ne répondent **que si le bouton droit est tenu** ; un autre réglage les rend toujours actives ; un troisième les coupe. Touches (modifiables, deux accords possibles par commande) : **W, S, A, D** avant, arrière, gauche, droite ; **E, Q** haut et bas dans le repère du monde ; **R, F** haut et bas dans le repère de la caméra ; **C, Z** rétrécir ou élargir le champ de vision. Les **flèches** déplacent aussi la caméra quand rien n'est enfoncé avec elles ; le pavé numérique 8, 2, 4, 6 si un réglage le demande. Les commandes de rotation de la caméra existent mais n'ont **pas** de touche par défaut.

**Mouvement.** Physique simple : l'appui donne une **accélération** (20 000 unités par seconde par seconde), un **amortissement** (10 par seconde, plafonné à 0,75 par image), aucune vitesse maximale propre ; la **vitesse de caméra** est un multiplicateur (réglable de 0,00001 à 10 000, courante 1 au départ dans les réglages, réglable à la molette ou par un curseur dont la plage visible va de 0,33 à 32). Une entrée inférieure à **0,2** (zone morte) est ignorée. La rotation n'a pas de physique par défaut (elle suit la souris). Le champ de vision se borne de **5° à 170°**, le tangage de −90° à 90° ; au relâchement des touches de champ de vision, le champ **revient** à sa valeur.

**Molette.** Vue orthogonale : zoom (§ 18.4). Perspective : vol en cours, la molette **change la vitesse de caméra de ±10 %** ; sinon elle **avance ou recule** la caméra le long de son axe (« dolly »), à la vitesse réglée (1 à 8, défaut 5) multipliée par **32**.

**Signets.** Dix signets, touches **0 à 9** pour y aller, **Ctrl + 0 à 9** pour poser. Un signet enregistre la **position** et, en perspective, la **rotation** de la caméra, plus la liste des **niveaux masqués** (restituée au saut) ; il ne porte ni champ de vision ni type de vue. Il est stocké dans les **réglages du monde** (donc dans le fichier de scène). Poser est une transaction nommée et annulable, avec un message de confirmation (« signet enregistré ») ; sauter n'est pas annulable et **déplace toutes les vues de niveau en même temps**, sans animation (saut sec) ; sauter vers un signet absent est refusé avec un message. Commandes additionnelles : effacer un signet, tout effacer, **compacter** (combler les trous des signets numérotés). Les signets au-delà de dix existent par un menu mais sans touche.

### 20.3 L'arbre de la scène : colonnes, filtres, recherche

**Colonnes.** Par défaut, deux colonnes visibles : la **visibilité** (une icône par ligne, à l'extrême gauche : priorité 0) et le **nom** (qui remplit) ; plus le **type** (priorité 20) dans l'arbre de l'éditeur de niveau. D'autres colonnes existent mais sont cachées par défaut : mobilité, calques, couches de données, **contrôle de source** (visible d'office si le contrôle de source est actif et le niveau en acteurs externes), **non enregistré** (visible d'office dans les mondes partitionnés). L'ordre est celui de la priorité de chaque colonne ; les colonnes ne se réordonnent pas par glisser `[à vérifier]`. Une colonne peut être déclarée **non masquable**. Un clic droit sur l'en-tête affiche ou cache les colonnes optionnelles ; certains modes (sélecteur d'acteur dans une fenêtre de propriétés) imposent **deux colonnes** seulement : nom (60 %) et type (40 %).

**Tri.** Un seul tri actif : par défaut **par nom, croissant**. Un clic sur un titre trie ; le clic suivant inverse ; la barre de tri du niveau supérieur ne combine pas deux colonnes dans l'arbre (le tri secondaire de l'en-tête est ignoré ici). Les dossiers se trient avant les acteurs `[à vérifier]`. Un tri est **différé** (§ 19.2) pour ne pas se refaire à chaque changement.

**Filtres.** Un champ de **recherche** (délai de 0,2 s, § 19.2) filtre sur les chaînes que **chaque colonne fournit** pour une ligne : nom, type, et celles des colonnes visibles ; les lignes parentes d'une ligne qui correspond restent visibles (arbre « montrer le parent ») ; un mode d'expression complexe (opérateurs, comparaison, parenthèses) existe dans la bibliothèque de filtres `[à vérifier : activé pour cet arbre ?]`. Quatre bascules mémorisées dans les réglages de l'utilisateur : **seulement la sélection**, **seulement le niveau courant**, **seulement les couches de données courantes**, **masquer les acteurs temporaires**. Une **barre de filtres** (puces ajoutables, par classe d'acteur, avec des filtres textuels personnalisés partagés entre arbres) se place sous le champ ; elle est réglable pour être masquée.

### 20.4 L'inspecteur : couleurs, vecteurs, structures, ordre des catégories

**Couleurs.** Un champ de couleur est une **pastille** (70 sur 20 pixels, coins arrondis à 4) ; si la couleur n'est pas opaque, la pastille est coupée en deux : la moitié avec la **transparence** sur un damier, l'autre **opaque**, pour que l'on voie toujours la teinte. Un clic gauche ouvre le **sélecteur de couleur** dans une petite fenêtre ancrée à la pastille (en menu si la pastille est déjà dans un menu), ou **en ligne** si la propriété le demande. Le sélecteur est **un seul pour l'éditeur** : ouvrir celui d'une autre pastille le reprend. Pour plusieurs objets sélectionnés, la pastille montre la couleur du **premier** et un texte « valeurs multiples » en travers si elles diffèrent ; une modification s'applique à **tous**. Transaction : ouverte à l'ouverture du sélecteur ; **Annuler** restaure toutes les valeurs de départ (une valeur de départ **par objet**) ; **fermer ou valider** applique la dernière couleur choisie et clôt la transaction ; pendant un glissement dans le sélecteur, les valeurs vont aux objets **sans** historique (une propriété peut demander « seulement à la fin du geste »). La transparence est ignorée pour les couleurs de lumière. Les couleurs sont stockées en **espace linéaire** ou en **sRVB 8 bits** selon le type ; l'affichage corrige par le gamma de l'écran ; un indicateur peut forcer la lecture en sRVB. Le sélecteur se ferme tout seul si l'objet édité est **remplacé** (recompilation) : la transaction est alors **annulée**.

**Vecteurs, rotations, échelles.** Un vecteur se montre sur **une ligne** : trois cases de nombre, chacune précédée d'une **étiquette colorée** de l'axe (et d'une bulle qui nomme l'axe). Chaque case est une case de nombre à glisser (§ 18.1) ; avec les métadonnées d'une propriété numérique (§ 19.8) : plage dure, plage d'interface, pas, sensibilité. **Maj multiplie par 10** le pas du glissement ; **Ctrl le divise par 10** (défauts, modifiables par propriété). Un glissement est **une seule transaction** ; une frappe au clavier en est une aussi. Pour la **transformation** (position, rotation, échelle), la ligne a des menus de copie et de collage par composante (coller est une transaction nommée « coller la position » etc.), un bouton de remise à la valeur par défaut, et un **cadenas** qui verrouille les **proportions de l'échelle** (la valeur d'un axe modifiée, les deux autres suivent). Des valeurs différentes d'un objet à l'autre s'affichent « valeurs multiples » dans la case ; l'éditer applique la **même valeur** à l'axe concerné de tous les objets sélectionnés `[à vérifier]`.

**Structures.** Une structure est un **groupe repliable** dans l'inspecteur : son titre porte un résumé en une ligne quand c'est utile (les vecteurs, les couleurs en sont) ; ses champs forment des lignes enfants, avec l'indentation d'un niveau. Une structure peut avoir une **personnalisation** (couleur, vecteur, transformation, plage) qui remplace son tracé. Les champs enfants se rangent dans l'ordre de **déclaration** ; une propriété peut être cachée, avancée (sous « avancé », repliée) ou en lecture seule. **Valeurs par défaut** : un petit bouton de remise au défaut apparaît quand la valeur diffère, **par champ**.

**Ordre des catégories.** Les catégories se rangent par **classe de priorité**, de la plus haute à la plus basse : variables, transformation, importantes, spécifiques au type, **défaut**, rares. Dans une classe, elles gardent l'ordre de leur **création** (celui de la déclaration de la classe, parent d'abord). Une personnalisation peut remplacer l'ordre par une fonction de tri sur toutes les catégories. Les propriétés « avancées » d'une catégorie se replient sous un bloc « avancé » au bas de cette catégorie.

### 20.5 Le document : ouvrir un niveau, contrôle de source, restauration après plantage

**Ouvrir un niveau.** La personne choisit un niveau dans une fenêtre de sélection (navigateur de niveaux). Enchaînement lu : (1) refus si une construction d'éclairage est en cours ; (2) **si des paquets sont modifiés**, une fenêtre propose **Enregistrer / Ne pas enregistrer / Annuler** (une liste à cocher des paquets modifiés, niveaux et contenus) ; Annuler arrête tout ; (3) si une **partie lancée dans l'éditeur** est en cours, avertissement : elle serait terminée ; refus possible ; (4) si le niveau en mémoire n'a **jamais** été enregistré, avertissement qu'il serait perdu ; (5) le nom du niveau est écrit dans les réglages de l'utilisateur comme « dernier niveau ouvert » ; (6) **tous les modes d'édition sont désactivés** ; (7) chargement avec une barre de progression ; (8) si le chargement échoue, **un niveau vide** est créé à la place ; des avertissements de chargement sont émis ; (9) les noms de fichiers des niveaux sont réinitialisés. Au **démarrage**, l'éditeur ouvre un niveau de démarrage (dernier niveau ouvert ou niveau par défaut du projet, selon un réglage) `[à vérifier : ordre exact]`. Un chemin hors du projet est refusé avec un message.

**Contrôle de source à l'enregistrement.** Quand le contrôle de source est actif, enregistrer des paquets **interroge d'abord l'état de chaque paquet** (barre de progression « mise à jour de l'état »). Une **fenêtre de paquets** liste ceux qui ne peuvent pas être écrits tels quels, chacun avec **une case**, une icône d'état et une bulle : *en lecture seule*, *pas à jour* (une version plus récente existe), *extrait par quelqu'un d'autre*, *modifié ou extrait dans une autre branche* (avertissement dédié). Boutons : **Extraire la sélection** (demande le verrou au serveur ; peut être annulé en cours, la fenêtre se rouvre), **Rendre inscriptible** (retire l'attribut lecture seule, sans verrou), **Passer** (enregistrer tout le reste), **Annuler**. Quand la fenêtre apparaît à **la première modification** d'un paquet (et non à l'enregistrement), « Annuler » devient **Demander plus tard** (ne plus demander avant l'enregistrement). Sans serveur joignable, un avertissement dit que l'on **travaille hors ligne** puis l'enregistrement a lieu. Un fichier en lecture seule **sans contrôle de source** donne un message d'impossibilité. Pour certains fournisseurs de contrôle de source, l'extraction est **automatique** et seules les anomalies posent une question `[à vérifier : quels fournisseurs]`.

**Restauration après plantage.** À l'enregistrement automatique (§ 19.9), si la méthode « copie et restauration » est choisie (hors lancement sous débogueur), un **fichier de restauration** est tenu à jour à chaque changement de l'ensemble des paquets modifiés (nom de paquet, étiquette, chemin de la copie). Au **démarrage suivant**, s'il reste des paquets à restaurer (et si le lancement n'est ni sans surveillance ni forcé à refuser), une **fenêtre modale « restaurer des paquets »** (1000 sur 550) liste chaque paquet avec une case ; la personne coche ceux à restaurer. Les paquets choisis sont **extraits** du contrôle de source (échec toléré : ceux qui ont pu l'être sont restaurés), **déchargés** s'ils sont chargés (le niveau courant est rechargé après), puis la copie **remplace** l'original (un paquet qui n'existait pas encore sur le disque est créé). Si la restauration **échoue**, le fichier de restauration est **gardé** pour une prochaine tentative ; sinon, **refus ou succès**, il est supprimé : la même question n'est jamais posée deux fois.

### 20.6 Le mode sans fenêtre

Complète § 19.10. **Script** : un travail de type « exécuter un script Python avec le projet » lit un argument de script (entre guillemets si besoin, avec échappements), force l'activation de l'interface de script, lance les scripts de démarrage, **active le contrôle de source** pour la durée du script (un travail sans fenêtre ne l'active pas de lui-même), exécute le script **en mode sans surveillance** (aucune fenêtre modale : les boîtes de dialogue prennent leur réponse par défaut), et rend le code **0** si le script se termine sans erreur, **−1** sinon (argument absent, support indisponible, erreur d'exécution). **Sans surveillance** : un drapeau de ligne de commande (ou un test automatique) fait que toute question à la personne est sautée avec sa valeur par défaut, y compris l'offre de restauration (§ 20.5). **Cuisson** : n'est pas lue ici ; voir la spec des assets, registre et cuisson `[à vérifier : code de sortie et option d'itération]`. **Liste des modules chargés** : non lue `[à vérifier]`. Aucune fenêtre, aucune interface, aucun rendu, aucun son sauf demande ; les modules d'éditeur nécessaires sont chargés quand même.

### 20.7 Ce que deviennent les enfants d'un acteur supprimé

Lu dans le chemin de destruction : **les enfants ne sont pas supprimés avec leur parent.** Au moment de détruire un acteur, **ses enfants sont détachés en gardant leur transformation dans le monde** (ils ne bougent pas), l'acteur est détaché de son propre parent de la même façon, puis détruit ; un évènement signale chaque détachement (l'arbre se met à jour). Un enfant qui était **aussi sélectionné** est supprimé avec lui (la suppression traite la sélection). Les enfants d'un acteur supprimé gardent donc leur dossier (non remonté) et deviennent des acteurs de **racine** `[à vérifier : le dossier est-il celui de l'enfant ou celui du parent supprimé]`. Avant de supprimer, une **vérification de références** peut demander confirmation : l'acteur est référencé par le script du niveau, par un autre acteur, par un niveau de détail ou, optionnellement, par une référence faible ; les groupes d'acteurs ne comptent pas ; une référence d'un enfant-composant de l'acteur lui-même est ignorée. Une confirmation peut s'appliquer « à tous » les suivants. Le monde ne se supprime pas lui-même : l'acteur de réglages du monde ne se détruit jamais.

### 20.8 Défauts, exigences et questions

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|---|---|---|---|:---:|:---:|
| EDT-F61 | Deux manipulateurs coexistent avec des comportements un peu différents | un nouveau (outils d'interaction) et un ancien pour deux modes et les cas de repli (20.1) | des écarts de survol, de taille de zone de saisie, d'annulation selon le mode ; le code se maintient en double | hors liste | moyenne |
| EDT-F62 | Les valeurs du manipulateur sont des constantes d'unités d'écran fixées dans le code | rayons, longueurs, tailles de poignées (20.1) | non réglables par la personne (seul un coefficient global) ; ne suivent pas la densité de l'écran | hors liste | basse |
| EDT-F63 | La vitesse de la molette en perspective dépend d'un réglage numérique 1 à 8 qui n'est pas la vitesse affichée | molette : 32 × vitesse numérique, hors de la vitesse courante (20.2) | deux vitesses de caméra incohérentes à l'écran (vol et molette) | hors liste | basse |
| EDT-F64 | Les signets vivent dans le fichier de scène partagé | stockés dans les réglages du monde (20.2) | un signet personnel se commit avec la scène et fait un conflit entre deux personnes | hors liste | moyenne |
| EDT-F65 | Une transaction de sélecteur de couleur s'ouvre à l'ouverture et peut rester ouverte longtemps | transaction tenue pendant que la fenêtre est ouverte (20.4) | l'annuler ou l'annuler/rétablir ailleurs en même temps est interdit ou mal défini ; si l'objet est remplacé, la transaction est abandonnée | hors liste | moyenne |
| EDT-F66 | Le contrôle de source interroge l'état de chaque paquet à l'enregistrement | une requête de mise à jour d'état à chaque enregistrement (20.5) | un enregistrement ralenti de la durée du réseau ; hors ligne : un avertissement à chaque fois | D13 | moyenne |
| EDT-F67 | La restauration après plantage est liée à un réglage et à l'absence d'un débogueur | méthode « copie et restauration » et test de présence d'un débogueur (20.5) | par défaut, un plantage n'offre rien si la méthode n'est pas choisie ; aucun journal de ce qui a été perdu | D11 (en partie) | moyenne |
| EDT-F68 | Les enfants d'un acteur supprimé sont détachés en silence | détachement avec garde de la transformation mondiale (20.7) | une hiérarchie de vingt objets perd son parent sans avertir ; rien dans l'arbre ne dit que les enfants ont été « libérés » | hors liste | basse |

**`[à vérifier]` de cette section.** Le dossier des enfants détachés ; la commande de cuisson et ses codes de sortie ; la persistance des colonnes de l'arbre ; la valeur par défaut de la vitesse de caméra par vue (réglage persisté par vue).

**Ce que cela demande au design (minimum).**

- EX-77 : un manipulateur de taille constante à l'écran, avec poignées d'axe, de plan et d'écran (déplacement), anneaux et boule de rotation, mise à l'échelle par axe et uniforme, un survol qui change la couleur et l'épaisseur, une zone de saisie en **pixels** réglable, et des axes absents quand ils sont perpendiculaires à la vue (EDT-F61, EDT-F62).
- EX-78 : un glissement du manipulateur est une **transaction unique** ouverte à l'appui et fermée au relâchement ; Échap l'annule ; Alt crée des copies dans une transaction séparée ; les flèches poussent la sélection au pixel d'écran avec répétition.
- EX-79 : l'orbite, le vol, la translation et l'avance de la caméra ont chacun un geste par défaut **et** sont tous remappables ; la vitesse de caméra est une valeur unique affichée, unique source pour le vol et la molette (EDT-F63) ; les entrées inférieures à une zone morte sont ignorées ; le déplacement a une accélération et un amortissement réglables.
- EX-80 : au moins dix signets de caméra (position, rotation, champ de vision, type de vue), poser est annulable, sauter est instantané ou animé selon un réglage, et les signets se rangent dans les réglages de la personne (EDT-F64, Q-45 tranchée).
- EX-81 : un arbre à colonnes avec colonne de visibilité, nom et type, colonnes optionnelles masquables, tri sur une colonne avec inversion, recherche par texte sur les chaînes de toutes les colonnes visibles avec les parents conservés, bascules mémorisées (sélection seulement, niveau seulement, masquer le temporaire) et une barre de filtres par type.
- EX-82 : les couleurs, vecteurs et structures de l'inspecteur : une pastille de couleur avec transparence visible et valeurs multiples ; un sélecteur unique dont l'ouverture est **une** transaction annulable ; un vecteur en ligne avec étiquettes d'axe colorées, Maj et Ctrl comme multiplicateurs, copier et coller par composante, cadenas de proportion pour l'échelle ; des structures repliables avec remise au défaut par champ `[à vérifier : lue pour les propriétés simples seulement]` ; des catégories rangées par classe de priorité puis par ordre de création (EDT-F65).
- EX-83 : l'ouverture d'un niveau propose Enregistrer, Ne pas enregistrer ou Annuler avant de décharger, avertit d'une partie en cours, mémorise le dernier niveau, et **ne détruit pas** le niveau courant si le chargement échoue.
- EX-84 : un enregistrement avec contrôle de source passe par une liste à cocher des paquets qui posent problème (lecture seule, pas à jour, pris par quelqu'un d'autre, autre branche), avec les quatre choix lus ; une requête d'état mise en cache ou asynchrone (EDT-F66).
- EX-85 : la restauration après plantage est **offerte par défaut**, liste ce qui peut être récupéré avec son horodatage, laisse choisir, garde la copie tant qu'elle n'est pas restaurée ou refusée, et n'efface jamais l'original sans que la copie soit complète (EDT-F67).
- EX-86 : un travail sans fenêtre rend un code de sortie qui dit si tout a réussi, ne pose aucune question, et peut activer le contrôle de source ; tout ce qu'il fait est une commande (pilotage).
- EX-87 : supprimer un acteur **libère** ses enfants en gardant leur transformation mondiale, dans la **même** transaction que la suppression, et l'arbre en avertit (EDT-F68).

**Questions pour le design.**

- Q-52 : le manipulateur a-t-il une seule implémentation, avec les modes « déplacer et tourner autour de l'axe vertical » et « deux dimensions » comme variantes de la même ? (Unreal : deux.)
- Q-53 : la molette en perspective avance-t-elle la caméra ou règle-t-elle la vitesse ? (Unreal : avance en dehors du vol, règle la vitesse pendant.)
  Tranchée : DEC-292 — la molette en perspective, hors vol, avance la caméra.
- Q-54 : un signet inclut-il le champ de vision et l'exposition ? (Unreal : non.)
- Q-55 : la restauration est-elle toujours active ou comme choix de l'utilisateur ? Quelle fréquence de copie ?
  Tranchée : DEC-292 — la restauration après plantage est proposée par défaut.
- Q-56 : un acteur supprimé libère-t-il ses enfants (Unreal) ou les supprime-t-il avec lui, avec un avertissement ? (Réponse à Q-51 : Unreal les libère.)
  Tranchée : DEC-292 — un objet supprimé libère ses enfants à leur place, dans la même annulation, avec un avertissement dans l'arbre.
- Q-57 : les signets de caméra suivent-ils la règle de DEC-291 pour la caméra des vues (réglages de la personne) ou restent-ils dans la scène, partagés (Unreal) ? Un signet de scène partagé peut être utile à une équipe : deux listes (personnelle et partagée) sont possibles.
  Tranchée : DEC-292 — les dix signets de caméra se gardent dans la scène, comme Unreal (à la différence de la caméra des vues, DEC-291).

**Actions et états pilotables des sections 20.1 à 20.7**

| Action ou état | Nature | Canal dans Unreal | Pilotable sans interface graphique ? | Remarque |
|---|---|---|:---:|---|
| Taille du manipulateur, repère, mode | réglage et action | réglages de l'éditeur, barre de la vue, raccourcis | partiel | taille de −10 à 150 |
| Pousser la sélection d'un pas d'écran | action | clavier (flèches) | non | 0,2 s puis 0,1 s |
| Orbiter autour de la sélection, inverser le panoramique, vitesse selon la distance | réglage | réglages de l'éditeur | oui par fichier | éteints par défaut |
| Touches de vol (type : toujours, bouton droit, jamais) | réglage | réglages de l'éditeur | oui par fichier | bouton droit |
| Vitesse de caméra courante, plage | réglage | barre de la vue, réglages | partiel | 1 ; 0,00001 à 10 000 |
| Poser, sauter, effacer, compacter les signets | action | raccourcis, menu de la vue | non `[à vérifier]` | 10 signets, touches 0 à 9 |
| Colonnes, tri, filtres de l'arbre | action et réglage | en-tête, barre de filtres, réglages | non | quatre bascules mémorisées |
| Ouvrir un niveau, enregistrer | action | menu, script, console | oui par script | 20.5 |
| Extraire, rendre inscriptible | action | fenêtre d'enregistrement, script de contrôle de source | partiel | |
| Offrir la restauration, refuser automatiquement | réglage et option | préférences, ligne de commande | oui | refus par option de ligne de commande |
| Exécuter un script en mode sans fenêtre | action | ligne de commande | oui | codes 0 et −1 |
| Supprimer des acteurs (avec avertissement de références) | action | commande de l'éditeur, script | oui par script | libère les enfants |
