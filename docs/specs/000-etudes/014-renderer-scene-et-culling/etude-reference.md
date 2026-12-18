# Spec — Scène de rendu et culling

| | |
|---|---|
| **Chantier** | P3 |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 ; § 17 ajoutée le 2026-12-05 (DEC-290) |
| **Modules UE parcourus** | Renderer (visibilité, scène, GPU Scene, commandes de dessin de mesh, culling d'instances, culling de scène, HZB et occlusion), Engine (représentants de rendu des primitives, données d'instance, composants de primitive, mise à jour de fin de frame), shaders de culling d'instances |
| **Design associé** | `docs/specs/P3/014-renderer-scene-et-culling/spec-technique/renderer.md` |

## 1. Périmètre

Cette spec couvre le trajet d'un objet de jeu jusqu'à la liste de draws : la représentation de la scène côté rendu (primitives, représentants de rendu, données d'instance, GPU Scene), la manière dont le thread de jeu notifie ajouts, retraits et déplacements, la détermination de la visibilité (frustum, distance, taille à l'écran, niveau de détail, occlusion), la génération et le cache des commandes de dessin de mesh, le tri et la fusion d'instances, et le culling d'instances sur GPU avec arguments indirects.

Sont laissés à d'autres specs : le shading et l'éclairage (`renderer-shading-et-eclairage`), y compris les interactions lumière-primitive et le culling propre aux cartes d'ombre virtuelles ; les internes de la géométrie virtualisée (`geometrie-virtualisee`) : seule l'interface avec Nanite est décrite ici ; le render graph (`render-graph`) ; les shaders et pipelines (`shaders-et-pipelines`) ; l'upscaling. Sont ignorés : mobile, consoles, ray tracing, VR et rendu stéréo, OpenGL et D3D11. Cibles : macOS/Metal d'abord, puis D3D12 et Vulkan.

Les implémentations concrètes de représentants de rendu (maillage statique, instancié, squelettique) n'ont été lues qu'à travers leur interface publique `[à vérifier]`.

## 2. Rôle du système

1. Maintenir, côté rendu, une copie compacte de chaque objet dessinable : bornes, transformation, drapeaux, distances de culling, caractéristiques d'occlusion.
2. Recevoir du thread de jeu, par lots, les créations, suppressions et changements de transformation ou d'instances, et les appliquer à un moment unique de la frame.
3. Maintenir sur le GPU un miroir persistant de ces données (GPU Scene) : enregistrement par primitive, enregistrement par instance, données utiles par instance, par mise à jour incrémentale.
4. Pour chaque vue, déterminer sur CPU quelles primitives sont visibles (frustum, distance, taille à l'écran, occlusion de la frame précédente), et quel niveau de détail dessiner.
5. Générer, pour chaque passe et chaque vue, la liste des commandes de dessin de mesh : réutiliser celles mises en cache pour la géométrie statique, en construire à la volée pour le reste, trier, fusionner les commandes identiques.
6. Faire éliminer sur GPU les instances invisibles, compacter celles qui restent dans un tampon d'identifiants, et remplir les arguments de draws indirects.
7. Fournir aux autres systèmes (ombres, Nanite, effets) des points d'extension pour réagir aux changements de scène et partager les données de vue.

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Primitive | objet dessinable de la scène | un composant de jeu qui produit de la géométrie |
| Représentant de rendu (proxy de scène) | copie côté rendu des données d'une primitive | créé sur le thread de jeu, muté seulement sur le thread de rendu |
| Informations de primitive | enregistrement de scène lié à une primitive | porte les commandes en cache, les emplacements GPU, les liens d'éclairage |
| Pertinence de vue | déclaration par primitive de ce qu'elle dessine pour une vue | statique, dynamique, ombre, translucide, etc. |
| Mesh statique / dynamique | géométrie déclarée une fois à la création / regénérée à chaque frame | deux chemins très différents |
| Commande de dessin de mesh | description complète d'un draw : pipeline, flux de sommets, liaisons de shaders, arguments | cachable et partageable |
| Seau d'état (state bucket) | regroupement de commandes de dessin identiques avec un compteur | base de l'instanciation automatique |
| GPU Scene | miroir GPU persistant des primitives et instances | lu par tous les shaders de rendu |
| Culling d'instances GPU | passe de calcul qui trie les instances visibles par commande | écrit l'identifiant d'instance et incrémente le compteur de l'argument indirect |
| HZB | pyramide hiérarchique de profondeur | sert au test d'occlusion |
| Requête d'occlusion matérielle | compte de pixels passant le test pour une boîte englobante | résultat lu avec retard |
| Culling de scène (Scene Culling) | grille de hachage spatial hiérarchique des instances | alimente le culling GPU de Nanite et le tri CPU des groupes d'instances |
| Extension de scène | module branché sur les mises à jour de scène | reçoit les ensembles d'ajouts, retraits, mises à jour |
| Visibilité toujours vraie | primitives exclues du culling CPU | de fait, les primitives Nanite |

## 4. Flux de bout en bout

### 4.1 Un mesh statique, de l'ajout au draw

1. **Thread de jeu, enregistrement du composant.** Le composant crée son représentant de rendu et l'enregistre avec sa matrice, ses bornes monde et locales. Les ajouts sont traités par lots et partent dans une seule commande vers le thread de rendu. Cette commande fixe la transformation initiale, crée les ressources de rendu, puis inscrit un ordre d'ajout dans une file de mises à jour de la scène. Rien n'entre encore dans les tableaux de scène.
2. **Thread de jeu, fin de frame.** Les changements de transformation sont accumulés pour les composants marqués sales. Cette étape tourne en parallèle sur plusieurs threads. Chaque composant produit un petit paquet (représentant, matrice, bornes) ; l'ensemble est transmis au thread de rendu en une commande.
3. **Thread de rendu, début de rendu de la frame, mise à jour de scène.** Un point unique applique toute la file : d'abord les retraits (ils sont triés par type de représentant, puis comblés par échanges pour garder les tableaux compacts), puis les ajouts (allocation d'un identifiant persistant, insertion dans le groupe de son type par une chaîne d'échanges), puis les déplacements, puis les changements d'instances. Les extensions de scène sont prévenues avant et après, avec les listes de ce qui a été ajouté ou retiré.
4. **Création des données statiques (tâches parallèles).** Pour chaque primitive ajoutée, le représentant déclare ses meshes statiques une seule fois. Pour chaque mesh et chaque passe qui accepte le cache, une commande de dessin est construite (sélection de shaders, liaisons, flux de sommets) puis rangée dans un seau d'état de la scène : si une commande identique existe, son compteur augmente. L'information « quelle commande, dans quelle passe » est conservée par mesh. Ce travail se fait par lots de douze primitives environ.
5. **Écriture dans la GPU Scene.** Les primitives marquées sales (ajout, déplacement, changement d'instances, données personnalisées) reçoivent un emplacement ; leurs enregistrements sont reconstruits en parallèle au-delà de 2048 éléments, puis envoyés au GPU par écriture dispersée (scatter). Si rien n'est sale, cette étape ne fait rien.
6. **Visibilité, par vue (tâches).** Un balayage de toutes les primitives de la scène par blocs de 32 : test de frustum sur la sphère et la boîte, rejet par taille d'écran minimale, rejet par distance min/max avec zone de fondu. Puis, pour les primitives visibles, test d'occlusion contre l'historique de la frame précédente.
7. **Pertinence et LOD.** Pour chaque primitive visible, le représentant est interrogé (appel virtuel) sur ce qu'il dessine pour cette vue ; le niveau de détail est choisi par seuils de taille d'écran ; pour chaque mesh statique du niveau retenu, la commande en cache est ajoutée à la liste visible de chaque passe concernée. Les meshes non cachables ou à arguments dépendant de la vue sont mis en file pour une construction à la volée.
8. **Préparation de passe (tâche par passe et par vue).** Les commandes visibles, plus les commandes dynamiques, sont triées (clé de tri, puis seau d'état) ; les commandes consécutives de même seau d'état et de même charge de culling sont fusionnées en une seule ; un argument de draw indirect est alloué par commande restante ; les plages d'instances de chaque primitive sont écrites dans un équilibreur de charge (groupes de 64).
9. **Passes de calcul GPU.** Un passage par mode de traitement : pour chaque instance, test de validité, distance, taille d'écran, frustum, éventuellement HZB de la frame précédente ; si visible, l'instance s'ajoute atomiquement au compteur de l'argument indirect et son identifiant est écrit dans un tampon. Si l'ordre des instances doit être préservé, une compaction en deux phases (somme préfixe par blocs, puis écriture) suit.
10. **Draws.** Chaque commande fusionnée est soumise : état de pipeline s'il change, flux de sommets, liaisons de shaders, puis un draw indexé indirect avec les arguments remplis par le GPU. Un cache d'état évite les rebinds redondants entre commandes consécutives.

### 4.2 Mesh dynamique

Pour les primitives qui déclarent une pertinence dynamique, le représentant est interrogé à chaque frame et chaque vue visible. Il remplit un collecteur de meshes (allocations de durée d'une frame). Les données d'instance et de primitive de ces meshes sont écrites à la volée dans une plage dédiée de la GPU Scene, après les primitives persistantes, puis téléversées une fois par vue. Les commandes de dessin sont reconstruites à chaque frame dans la tâche de préparation de passe. Les représentants qui ne savent pas être interrogés en parallèle sont traités sur le thread de rendu.

### 4.3 Chemin « rien ne change »

Aucune commande de mise à jour : les étapes 1 à 5 se réduisent à un balayage vide de la file. Les commandes statiques en cache et la GPU Scene sont réutilisées telles quelles. Mais les étapes 6 à 10 sont refaites en entier pour chaque vue et chaque passe : tableaux par vue réinitialisés à la taille de la scène, balayage de frustum de toutes les primitives, appel de pertinence pour chaque primitive visible, tri et fusion de commandes, remplissage de l'équilibreur, téléversement des arguments indirects et des tampons de décalages, passes de culling GPU. Rien n'est conservé d'une frame à l'autre côté visibilité, hormis l'historique d'occlusion et les commandes de dessin cachées.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | création, suppression d'une primitive | thread de jeu | par composant, en lot | création du représentant sur le thread de jeu |
| entrée | changement de transformation et bornes | thread de jeu | par composant sale, fin de frame | accumulé en parallèle, une commande pour tous |
| entrée | changement de données d'instance (delta) | thread de jeu | par composant d'instances | suivi par instance côté composant, voir 9 |
| entrée | distances de dessin, de culling d'instance, données personnalisées, transformation précédente | thread de jeu | à la demande | commandes typées dans la file |
| entrée | description des vues (matrices, frustum, origine de culling, échelle de LOD) | rendu de la scène | par frame | une visibilité par vue |
| entrée | HZB et historique d'occlusion de la frame précédente | rendu, état de vue | par frame et par vue | |
| entrée | écrivains GPU de données d'instance | systèmes d'effets, animation | par frame | écriture déférable à une passe ultérieure |
| sortie | listes de commandes de dessin triées, par passe et par vue | passes de rendu | par frame | |
| sortie | tampons d'identifiants d'instance et arguments indirects | passes de rendu | par frame | remplis par le GPU |
| sortie | tampons de la GPU Scene (primitives, instances, données utiles, lightmaps, lumières) | tous les shaders | persistants | résolus en paramètres RDG |
| sortie | ensembles d'ajouts, retraits, mises à jour | extensions de scène | par mise à jour | durée de vie du graphe |
| sortie | vues de culling packées, masque d'instances déformantes | Nanite, ombres, culling d'instances | par frame | format partagé avec Nanite |
| sortie | résultats de culling hiérarchique (cellules, chunks) | Nanite, tri CPU des groupes d'instances | par frame et par vue | |

Contrat attendu des autres systèmes : un identifiant de primitive persistant et stable (distinct de l'indice compact, qui change à chaque suppression), un accès aux données de la GPU Scene par identifiant d'instance, et la garantie que les données de la frame sont à jour avant la première passe qui les lit.

## 6. Modèle d'exécution

- **Thread de jeu.** Crée les représentants, calcule les bornes, accumule les mises à jour. L'étape de fin de frame peut s'exécuter en parallèle (réglable, désactivée par défaut dans certains modes éditeur). Les composants dont la transformation change et qui possèdent des meshes statiques cachés sont détruits et recréés au lieu d'être mis à jour.
- **Thread de rendu.** Seul propriétaire des tableaux de scène. Toute la mise à jour de scène (retraits, ajouts, déplacements, instances) est une boucle séquentielle sur ce thread. Elle attend d'abord la fin des listes de commandes RHI en vol, car elle peut modifier des représentants.
- **Tâches.** Création des meshes statiques et des commandes en cache (parallèle par lots), reconstruction des enregistrements GPU Scene (parallèle au-delà d'un seuil), mise à jour du culling de scène (asynchrone), visibilité par vue (frustum par tâches de plusieurs mots de 32 primitives, occlusion, pertinence par paquets, lumières), collecte des meshes dynamiques (jusqu'à quelques tâches), préparation de chaque passe (tâche par passe et par vue).
- **Ordre dans la frame.** Mise à jour de scène et GPU Scene → visibilité et pertinence → fin de collecte dynamique → téléversement des primitives dynamiques de chaque vue → initialisation de l'état d'instance par vue → début du culling différé → prépasse → occlusion et construction HZB → ombres → passe de base. Le culling GPU d'instances est groupé : les passes appellent la construction de leurs commandes, les lots sont fusionnés (un lot par HZB distinct) et ne s'exécutent qu'à la fin de l'enregistrement du graphe, ou au drainage.
- **Parallélisme possible :** frustum par plages de primitives, pertinence par paquets, préparation de passes entre elles, collecte dynamique. **Non parallèle :** mise à jour de la scène elle-même, résolution des requêtes d'occlusion sur CPU dans certaines configurations, représentants dynamiques non sûrs en parallèle, création d'identifiants de pipeline (table globale protégée par verrou lecteur-écrivain).
- **Latence de l'occlusion.** Les résultats de requêtes matérielles viennent de une ou plusieurs frames en arrière ; la lecture demande l'attente du résultat. Le test HZB sur CPU est lu après copie vers un tampon lisible, avec une frame de retard.

## 7. Mémoire

- **Tableaux de scène en SoA, compacts.** Environ une douzaine de tableaux parallèles indexés par l'indice compact : pointeur de primitive, matrice (double précision), pointeur de représentant, bornes (sphère et boîte, distances), drapeaux compacts, drapeaux d'occlusion, bornes d'occlusion, identifiants de composant, indice d'octree, plus deux tableaux de bits. Les primitives sont regroupées par type de représentant, dans un tableau trié par préfixe ; l'insertion ou le retrait d'une primitive déclenche une chaîne d'échanges dans tous les tableaux, de son groupe jusqu'au dernier.
- **Deux identités.** Indice compact (change à chaque retrait) et identifiant persistant (alloué par un allocateur de plages, avec table de correspondance). Les structures GPU utilisent l'identifiant persistant.
- **GPU Scene.** Enregistrement de primitive : 44 vecteurs à quatre flottants, soit 704 octets, comprenant matrices locale-monde actuelle et précédente et leurs inverses, position haute en précision étendue, bornes, drapeaux, décalages d'instances, données personnalisées. Enregistrement d'instance : 3 vecteurs à quatre flottants avec transformation compressée (4 sinon). Données utiles par instance de longueur variable. Identifiants d'instance sur 24 bits. Allocateurs de plages avec consolidation. Buffers redimensionnés par puissance de deux (primitives), en blocs de 16 Mo avec réservation d'environ 2 Go d'espace d'adresses lorsque les ressources réservées existent (instances, découpées en tuiles de 4096 instances). Le tampon d'instances est « structure de tableaux » par tuile.
- **Écriture dispersée.** Les mises à jour passent par des tampons de transfert mis en pool (taille maximale en pool réglable), écrits par plusieurs tâches, puis dispersés sur GPU.
- **Cache de commandes de dessin.** Par passe : une table de seaux d'état (commande + compteur) à l'échelle de la scène. Par mesh statique : une liste de références (passe, seau) compactée par masque de passes. Il existe environ quarante passes de mesh.
- **Par vue et par frame (allocateur de durée de scène).** Tableaux de la taille de la scène réinitialisés : visibilité, visibilité ray tracing, « définitivement non occlus », fondu possible, tampons de fondu, pertinence (un enregistrement par primitive). Listes de commandes visibles, stockage de commandes dynamiques, ensembles de pipelines minimaux, tampons d'identifiants de primitives, arguments indirects et décalages d'instances, éléments de l'équilibreur de charge.
- **Culling de scène.** Grille hiérarchique : blocs de 8×8×8 cellules, cellule minimale de 4096 unités de monde, chunks de 64 instances, bornes explicites quantifiées par chunk, buffers GPU persistants, double mise à jour sans modification en place.
- **Indirections sur le chemin chaud.** Pertinence : primitive → représentant → relevances statiques du mesh → commandes en cache (préchargement mémoire prévu dans la boucle). Frustum : bornes en SoA, accès direct. Les ajouts d'un représentant par appel virtuel et les accès aux commandes en cache restent des suivis de pointeur.

## 8. Invariants

- **INV-1.** Les tableaux de scène sont compacts et ordonnés par type de représentant ; la table des décalages de type est toujours cohérente avec eux. Les primitives « toujours visibles » forment la fin du tableau, alignée sur un mot de 32 bits, pour que les écritures parallèles de bits de visibilité ne se chevauchent pas.
- **INV-2.** Un ordre d'ajout est toujours la première commande d'une primitive ; au plus un payload de chaque type est conservé par primitive et par mise à jour (le dernier gagne). Une primitive ajoutée et supprimée dans la même mise à jour n'entre jamais dans la scène.
- **INV-3.** L'identifiant persistant d'une primitive ne change pas tant qu'elle vit ; il peut être réutilisé après sa suppression. Aucune structure ne conserve un indice compact au-delà d'une mise à jour.
- **INV-4.** Chaque mesh statique cachable a, par passe qui le cache, une référence valide vers un seau d'état ou une commande ; les seaux sont comptés, et un seau sans référence disparaît.
- **INV-5.** Le nombre d'instances inscrit dans une commande cachée doit rester égal au nombre d'instances de la primitive dans la scène, sauf si le représentant déclare que le nombre est lu dans la scène. C'est la raison pour laquelle un changement du nombre d'instances force parfois la reconstruction des commandes cachées.
- **INV-6.** Avant que la première passe lisant la GPU Scene ne s'exécute, toutes les primitives sales ont été envoyées ; les instances libérées sont marquées invalides par une passe de nettoyage avant toute réutilisation.
- **INV-7.** Les vues de culling secondaires doivent être enregistrées avant le début du culling différé ; une fois le lot traité, plus aucun contexte ne peut s'y ajouter.
- **INV-8.** Un identifiant d'instance GPU ne dépasse jamais la limite de 24 bits ; au-delà, les instances ne sont tout simplement pas dessinées.

## 9. Cas limites et pièges

- **CL-1. Recréation au lieu de mise à jour.** Un composant avec meshes statiques cachés dont la transformation change est entièrement retiré puis rajouté (retrait du cache de commandes, nouvelle création de représentant). Il faut donc déclarer comme « mobile » tout ce qui bouge, sans quoi le coût est celui d'une création à chaque déplacement.
- **CL-2. Changement du nombre d'instances.** Libération et réallocation des plages d'instances et de données utiles ; reconstruction des commandes cachées si le représentant n'indique pas lire le nombre dans la scène (hors Nanite). Les registres d'éclairage global et de champ de distance voient un retrait puis un ajout.
- **CL-3. Delta d'instances perdu au GPU.** Le composant suit les changements instance par instance, mais dès qu'une primitive est sale, son enregistrement complet et **toutes** ses instances sont renvoyées au GPU (seul l'état « sale » a trois catégories cumulatives : transformation, éclairage statique, autre). Déplacer une instance parmi cent mille réécrit les cent mille.
- **CL-4. Invalidations globales.** Changement de skylight, capture temps réel, matériaux de debug, VRS, accès profondeur/stencil par défaut : toutes les commandes cachées de la scène sont refaites. Un changement de l'échelle de distance de vue ou de la taille de tuile réenvoie la scène entière.
- **CL-5. Primitives sans borne.** Une sphère englobante nulle équivaut à invisible. Des bornes avec valeurs non numériques sont remplacées par une boîte vide après un avertissement.
- **CL-6. Distance de culling et fondu.** Le test se fait par défaut sur le bord de la sphère englobante (plus proche et plus lointain), avec une zone de fondu de largeur fixe autour de la distance maximale ; le fondu n'est calculé que si le représentant le demande.
- **CL-7. LOD sans hystérésis.** Le niveau de détail est un seuil de taille d'écran sans mémoire, avec transition par tramage temporel à deux échantillons selon les cas. Une primitive à la limite d'un seuil peut basculer à chaque frame si la caméra oscille.
- **CL-8. Occlusion.** Les boîtes testées sont élargies pour masquer le retard (nouvelle prise en compte après une absence de test, élargissement en monde et en pixels, distance sous laquelle on ne teste jamais). Une caméra qui téléporte invalide la validité des résultats de la frame précédente ; certaines primitives (première personne, déformation hors bornes) ne sont jamais testées. Les requêtes groupées donnent un état « non définitif ».
- **CL-9. Réglage d'occlusion trompeur.** La valeur initiale du sélecteur de système d'occlusion est « requêtes matérielles » (zéro), alors que son texte d'aide annonce la pyramide HZB comme défaut. La lecture tranche : aucune configuration du moteur ne remplace cette valeur sur les plateformes de bureau (seul le profil d'appareil d'iOS la pose, à zéro, explicitement) ; la fiche de plateforme autorise la HZB par défaut pour toutes les plateformes, y compris Mac, mais la condition demande aussi que le sélecteur soit non nul. Le défaut effectif est donc les requêtes d'occlusion matérielles, sur Mac comme sur Windows et Linux, tant qu'un projet ne change pas le sélecteur (le texte d'aide est faux ; une valeur « 2 » force la HZB même contre la fiche). Les requêtes elles-mêmes sont actives par défaut (un profil d'appareil Linux ARM précis les coupe, hors cible) ; la configuration de projet de chaque jeu n'est pas lue (non lue par nature) `[à vérifier]`. Le test d'occlusion par instance sur GPU est désactivé par défaut et marqué expérimental ; le test par primitive sur CPU est donc le seul actif sauf pour Nanite.
- **CL-10. Ordre des instances.** Préserver l'ordre de dessin des instances exige une compaction à deux phases et interdit la fusion d'instances automatique pour ces commandes.
- **CL-11. Primitives dynamiques à grande échelle.** Les identifiants de primitive dynamiques sont alloués après les persistants ; un dépassement de capacité du tampon impose un redimensionnement en cours de frame (après la prépasse) : la GPU Scene garde donc deux versions des tampons enregistrés pour les passes déjà construites.
- **CL-12. Limite d'identifiants.** 16,7 millions d'instances au total, partagées entre le persistant et le dynamique de la frame.

## 10. Coûts observés

Constats de lecture, aucune mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Boucle d'ajout, retrait, déplacement | thread, travail inutile | à chaque frame avec changements | nombre de changements × nombre de types × une douzaine de tableaux |
| Création du représentant et des meshes statiques | allocation, appel virtuel | à l'ajout | nombre de meshes × passes cachées |
| Reconstruction d'enregistrement GPU Scene | travail, mémoire | primitive sale | 704 octets + instances × 48 à 64 octets, intégralement |
| Réinitialisation des tableaux par vue | travail inutile | chaque frame, chaque vue | nombre de primitives de la scène, même immobile |
| Balayage de frustum | travail inutile | chaque frame, chaque vue | nombre de primitives × vues |
| Pertinence par primitive visible | indirection, appel virtuel | chaque frame, chaque vue | primitives visibles × vues |
| Interrogation des meshes dynamiques | appel virtuel, allocation par frame | chaque frame, chaque vue | primitives dynamiques visibles |
| Historique d'occlusion par primitive | indirection (recherche par hachage), attente de résultat | chaque frame, chaque vue | primitives testables |
| Génération, tri et fusion par passe et par vue | allocation, tri | chaque frame | commandes visibles × passes × vues |
| Équilibreur de charge et décalages CPU | travail inutile | chaque frame | primitives visibles × passes |
| Téléversement d'arguments indirects et de décalages | I/O | chaque frame | commandes fusionnées |
| Draws | CPU de soumission | chaque frame | commandes fusionnées (un draw indirect chacune) |
| Culling GPU d'instances | GPU | chaque frame | instances visibles côté CPU × vues |
| Table globale d'identifiants de pipeline | verrou lecteur-écrivain | construction de commandes en parallèle | nombre de commandes nouvelles |
| Octree des primitives | travail inutile | à l'ajout et au retrait | nombre de primitives ; il est entretenu alors qu'il n'est pas utilisé par défaut pour la visibilité |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `SCN-F1` | Culling CPU linéaire par vue | balayage de toutes les primitives de la scène à chaque frame et chaque vue (l'octree existe mais est désactivé par défaut) ; un tableau par vue de la taille de la scène réinitialisé même immobile | coût proportionnel à la taille de la scène et au nombre de vues (ombres comprises), même caméra et scène figées | D16, D7 | haute |
| `SCN-F2` | Pertinence recalculée par appel virtuel | pour chaque primitive visible et chaque vue, appel dans le représentant de rendu, sans résultat conservé entre frames | travail refait sans nécessité ; sauts mémoire sur le chemin chaud | D16, D7 | haute |
| `SCN-F3` | Un draw indirect par commande fusionnée, soumis par le CPU | la fusion automatique ne regroupe que des commandes consécutives de même seau d'état ; chaque commande restante est un appel séparé avec changements d'état, liaisons et flux de sommets ; pas de draw multiple indirect ni de liste de commandes bâtie par le GPU | le nombre de draws croît avec le nombre de combinaisons mesh/matériau/LOD visibles, par passe et par vue | D7 | haute |
| `SCN-F4` | Double culling et deux modèles de visibilité | CPU par primitive (frustum, distance, taille d'écran, occlusion), puis GPU par instance, avec des tests redondants ; les primitives Nanite sortent du chemin CPU, les autres non | travail dupliqué, comportements différents entre géométrie virtualisée et classique | D7 | moyenne |
| `SCN-F5` | Occlusion par requêtes matérielles et retours CPU | résultats lus 1 à N frames plus tard, avec attente possible du résultat ; boîtes élargies par heuristiques pour masquer les apparitions tardives ; test par instance GPU désactivé par défaut | apparitions tardives, risque de stall, dépendance entre GPU et CPU | D7, D3 | haute |
| `SCN-F6` | Mise à jour de scène séquentielle sur le thread de rendu | boucle unique d'ajouts et retraits avec chaînes d'échanges dans une douzaine de tableaux ; attente préalable des commandes RHI en vol | charge de rendu concentrée sur un thread lors des chargements de niveau ; le thread de jeu produit les représentants (création, allocation) | D2, D4 | moyenne |
| `SCN-F7` | Mise à jour GPU au grain primitive entière | une primitive sale renvoie son enregistrement et toutes ses instances ; le delta par instance suivi côté composant n'est pas exploité jusqu'au GPU | coût proportionnel au nombre d'instances d'une primitive modifiée | D16 | moyenne |
| `SCN-F8` | Représentations de données dupliquées | tampon de paramètres propre à chaque représentant, plus enregistrement de la GPU Scene, plus tableaux de scène en double précision, plus octree | mémoire, synchronisations et invalidations multiples à chaque changement | D4, D16 | moyenne |
| `SCN-F9` | Invalidations globales larges | un changement de skylight, de mode de debug, de VRS ou d'accès profondeur recrée toutes les commandes cachées ; une modification de l'échelle de distance de vue renvoie toute la GPU Scene | pics de frame sur un événement rare | D16 | moyenne |
| `SCN-F10` | LOD sans hystérésis | seuils d'écran sans mémoire | oscillations visibles aux limites, tramage temporel | hors liste | basse |
| `SCN-F11` | Allocations par frame de la préparation de passe | listes de commandes, stockages dynamiques, tables de distance pour le tri, ensembles de pipelines, tampons de décalages recréés par passe et par vue | nombreuses allocations sur le chemin de visibilité | D4 | moyenne |
| `SCN-F12` | Table globale de pipelines à verrou | recherche et création d'identifiants sous verrou lecteur-écrivain pendant les constructions parallèles | contention possible lors de rafales de nouvelles commandes | D2, D6 | basse |

## 12. Comportements discutables à ne pas reproduire

- Retirer et rajouter un composant à chaque déplacement quand il a des meshes statiques cachés : la contrainte vient du lien entre commande cachée et enregistrement de primitive.
- Deux chemins pour le même rendu (statique caché / dynamique à la volée) avec des règles de pertinence, de LOD et de GPU Scene différentes ; le choix dépend d'un drapeau de représentant.
- Conserver un octree entretenu mais non utilisé par défaut pour la visibilité.
- Un réglage dont le texte d'aide contredit la valeur initiale (système d'occlusion).
- Un état « sale » à trois catégories cumulatives qui force des envois complets.
- Un « hack » explicite : les primitives Nanite sont reposées dans la GPU Scene quand les commandes statiques sont recréées, faute de matériaux calculés.
- Le suivi d'un état dans les composants (delta par instance) rendu inutile au dernier maillon du pipeline.
- Distance de fondu et bords de sphère comme règle implicite de culling de distance.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Mises à jour par lots et typées.** La file de commandes par objet, avec payloads typés, drapeaux de saleté par type de changement et ensembles « avant/après » fournis aux extensions, est une bonne séparation entre notification et application. Les extensions de scène (culling de scène, ombres virtuelles, Nanite) s'y branchent sans toucher au cœur.
- **Cache des commandes statiques avec seaux d'état.** Le partage de commandes identiques avec compteur donne l'instanciation automatique à coût CPU nul à la visibilité ; le cache par passe et par mesh évite de recompiler ce qui ne change pas.
- **GPU Scene persistante avec allocateurs de plages et mise à jour dispersée.** Seuls les éléments sales sont envoyés ; instances et données utiles à longueur variable ; tuiles et ressources réservées pour croître sans copie.
- **Culling d'instances GPU avec équilibreur de charge par groupes de 64** et arguments indirects : le coût est indépendant de la structure des primitives, et la compaction à deux phases préserve l'ordre quand c'est nécessaire.
- **Culling groupé en un lot** par HZB distinct : un petit nombre de dispatches pour toutes les passes d'un rendu.
- **Identifiant persistant** distinct de l'indice compact, avec correspondance : permet à la fois la compacité CPU et la stabilité côté GPU.
- **Tableaux de scène compacts en SoA** et bits de visibilité alignés sur des mots : permettent un balayage parallèle sans verrou.
- **Régions « toujours visibles »** sorties du balayage CPU : bonne idée pour la géométrie virtualisée.
- **Culling de scène hiérarchique** (grille de cellules, chunks de 64 instances, mises à jour asynchrones, buffers persistants) : évite un test par instance sur GPU et fournit en prime un LOD par groupe sur CPU.
- **Fenêtre de vues de culling partagée** avec Nanite : une seule description de vue pour les deux pipelines.
- **Mises à jour de transformation parallélisées** à la fin de la frame de jeu et envoyées en une seule commande.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1.** Une scène immobile pour une caméra immobile doit coûter quasi rien côté CPU (visibilité, pertinence, commandes, téléversements) et côté GPU (culling, indirects) : le travail doit dépendre de ce qui change, pas de la taille de la scène ni du nombre de passes (D16).
- **EX-2.** Les notifications d'ajout, retrait, déplacement et changement d'instances doivent être regroupées, typées, appliquées à un point unique de la frame, et fournies aux extensions sous forme d'ensembles avant/après.
- **EX-3.** La mise à jour de la scène doit pouvoir s'exécuter en parallèle sans allocation sur le chemin chaud, y compris pour de gros lots d'ajouts et retraits (chargement de niveau) (D2, D4).
- **EX-4.** Les mises à jour GPU doivent avoir un grain compatible avec ce qui a changé : au minimum séparer transformation, données d'instance et données diverses, et ne renvoyer que les instances modifiées (D16).
- **EX-5.** La représentation GPU de la scène doit être persistante, à allocation par plages avec consolidation, et croître sans copie intégrale ; les limites (nombre d'instances, tailles) doivent être explicites et vérifiables.
- **EX-6.** Le coût du culling par objet et par vue doit être connu et borné ; le culling par vue ne doit pas exiger un balayage linéaire de la scène quand la scène est grande (D7).
- **EX-7.** Le pipeline doit converger vers un rendu piloté par le GPU : la liste de draws, leur nombre et la sélection des instances doivent être produits par le GPU lorsque c'est possible ; ce qui reste piloté par le CPU doit être listé et justifié (D7).
- **EX-8.** Une primitive doit avoir un identifiant stable pour toute sa durée de vie, utilisable par le GPU et par les extensions ; l'indice compact ne doit pas fuir hors de la mise à jour.
- **EX-9.** Les commandes de dessin de la géométrie statique doivent être cachées et partagées, et leur invalidation doit être ciblée : un changement global ne doit pas recréer toute la scène en une frame.
- **EX-10.** L'occlusion doit avoir une latence documentée, un résultat à définition claire (conservateur) et ne jamais bloquer le thread de rendu sur un résultat GPU.
- **EX-11.** Le choix du niveau de détail doit être déterministe et stable pour une même vue ; il doit être possible de le forcer par primitive, par vue ou globalement.
- **EX-12.** L'interface avec la géométrie virtualisée doit se limiter à : exclusion du culling CPU des primitives concernées, partage des vues de culling, partage des structures de culling de scène, mises à jour reçues par les mêmes ensembles avant/après.
- **EX-13.** Chaque étape (visibilité, nombre de draws, instances visibles, octets envoyés au GPU, nombre de primitives sales) doit exposer des compteurs lisibles et pilotables.

### Questions pour le design

- **Q-1.** Quelle structure de visibilité côté CPU (hiérarchie, grille, aucune) ou quelle part de cette visibilité faire sur GPU pour que le coût ne soit pas linéaire en nombre de primitives ? La visibilité par primitive doit-elle disparaître au profit du seul niveau instance ou cluster ?
- **Q-2.** Où fixer la frontière entre « statique » (déclaré une fois, mis en cache) et « dynamique » (reconstruit à chaque frame), et peut-on supprimer l'écart entre les deux chemins ?
- **Q-3.** Jusqu'où pousser le rendu piloté par le GPU sur Metal : génération des commandes de dessin sur GPU, buffers d'arguments indirects, groupes de commandes indirectes ? Les limites du backend Metal de l'app de référence sont établies dans `rhi` (section 5) : draws indirects à un seul draw par appel, pas de multi-draw à compte GPU ni de tampons de commandes indirectes, shaders de maillage déclarés non pris en charge sur Mac par la description de plateforme de l'app de référence ; ce que la plateforme Apple permet réellement reste à vérifier dans la documentation Apple, et le design tranche ce qu'il émule ou obtient autrement.
- **Q-4.** Quel grain de saleté et quel grain de téléversement (par champ, par instance) pour la GPU Scene ? Quelle disposition mémoire pour primitives et instances (taille d'enregistrement, compression des transformations, précision étendue autour de la caméra) ?
- **Q-5.** Comment les changements sont-ils notifiés : file typée, détection de changement dans le stockage de scène, ou autre ? Que devient la notion de représentant de rendu distinct du composant de jeu ?
- **Q-6.** Quel système d'occlusion retenir pour les objets non virtualisés (pyramide de profondeur de la frame précédente, deux passes sur GPU, requêtes) et quelle latence accepter ? Comment éviter les artefacts d'apparition sans élargir les boîtes par heuristique ?
- **Q-7.** Quelle politique de LOD (seuils, hystérésis, fondu) et quelle granularité (primitive, instance, cluster) ?
- **Q-8.** Comment fusionner automatiquement des commandes : par clé d'état stable, sans exiger que les commandes soient consécutives après tri ? Que devient le tri par passe (clé de profondeur, de shader, de distance pour le translucide) ?
- **Q-9.** Quelle unité de parallélisme pour la visibilité par vue (tranches de primitives, de cellules, d'instances) et quelle part des étapes peut chevaucher la frame précédente (D3) ?
- **Q-10.** Combien de vues de culling (principales, ombres, captures) le design doit-il supporter, et comment partager la description de vue avec la géométrie virtualisée ?
- **Q-11.** Quelle limite d'instances et de primitives pour la plateforme de référence, et que se passe-t-il à saturation (erreur, dégradation, rejet) ?

## 15. Limites de cette spec

- Non lu en détail : corps des constructeurs du culling de scène (lu par blocs de commentaires et structures) ; la construction de la HZB, son shader de test et l'historique d'occlusion par vue sont lus depuis le 5 décembre 2026 (section 17) ; culling par vue de lumière et cartes d'ombre virtuelles (autre spec) ; internes de Nanite (autre spec) ; implémentations concrètes des représentants (maillage statique, instancié, squelettique, terrain) `[à vérifier]`.
- Le sélecteur de système d'occlusion : valeur initiale lue (requêtes matérielles), aide annonçant le contraire ; la valeur effective après configuration du moteur et profils d'appareil est établie (requêtes matérielles par défaut, y compris sur Mac) ; seule la configuration d'un projet de jeu reste inconnue `[à vérifier]`.
- Le comportement exact des représentants qui demandent « nombre d'instances lu dans la scène » et le détail des cas où la recréation des commandes cachées est évitée sont décrits d'après le flux de mise à jour, non d'après chaque représentant `[à vérifier]`.
- Aucune mesure : les coûts sont des mécanismes lus. L'ordre de grandeur du coût de la boucle séquentielle d'ajout et retrait sur de très grands lots n'est pas établi.
- Support Metal : ce que la plateforme Apple permet réellement n'est pas établi ; seul le comportement du backend Metal de l'app de référence l'est, dans `rhi` (section 5). Restent non vérifiés ici : les ressources réservées et l'écriture atomique sur tampon d'arguments dans ce backend, et les capacités réelles de la plateforme Apple `[à vérifier]`.
- Non décrits ici, mais dans `geometrie-virtualisee` que l'architecte de `renderer` doit lire : la construction de la pyramide de profondeur, le culling en deux passes, les meshlets (clusters) et le visibility buffer. Cette spec ne couvre que le chemin CPU par primitive et le culling d'instances.
- Dépendances d'autres specs : thread de rendu et render graph (`render-graph`), RHI (`rhi`), shaders et pipelines (`shaders-et-pipelines`), boucle de frame (`core-boucle-de-frame`), tâches (`core-taches-threads`), éclairage et ombres (`renderer-shading-et-eclairage`), géométrie virtualisée (`geometrie-virtualisee`).

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. L'inventaire ci-dessous décrit ce qu'on peut déclencher ou lire dans UE ; les noms de commandes ne sont pas recopiés.

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Activer ou désactiver le culling de frustum CPU | réglage | console | oui | |
| Choisir le mode de balayage CPU (linéaire ou octree), nombre de primitives par tâche | réglage | console | oui | |
| Activer ou désactiver le culling d'instances GPU | réglage | console | oui | |
| Forcer le culling d'instances ou l'occlusion d'instances GPU | réglage | console | oui | expérimental |
| Autoriser l'ordre d'instances préservé | réglage | console | oui | |
| Choisir le système d'occlusion (requêtes ou HZB), activer les requêtes | réglage | console, profils d'appareil | oui | |
| Régler l'élargissement des boîtes d'occlusion, distance sans test | réglage | console | oui | |
| Forcer un niveau de détail, geler ou débrayer le fondu de LOD | réglage | console, éditeur (mode de vue) | oui | |
| Échelle de distance de vue, distances de culling de lumière | réglage | console, scalabilité, éditeur | oui | peut réenvoyer toute la GPU Scene |
| Distance min/max de dessin d'une primitive | réglage | éditeur (propriétés), code | partiel | |
| Taille de tuile d'instances, réservation, envoi complet à chaque frame | réglage | console | oui | débogage |
| Parallélisme de l'application des mises à jour de fin de frame | réglage | console | oui | |
| Mise à jour redondante de transformation (avertir, ignorer) | réglage | console | oui | déprécié en 5.8 |
| Parallélisme et taille de lot du cache de commandes, préparation de passe | réglage | console | oui | |
| Méthode de tri sans prépasse | réglage | console | oui | |
| Ordonnancement des tâches de visibilité (thread de rendu ou tâches) | réglage | console | oui | |
| Statistiques de commandes de dessin par passe, instanciation | lecture | console | oui | |
| Compteurs de GPU Scene (instances allouées, utilisées, primitives, octets) | lecture | statistiques, traces CSV | partiel | sorties pour outils plus que pour scripts |
| Dessin de debug de la GPU Scene (toutes, sélectionnées, mises à jour) | réglage | console | oui | rendu à l'écran seulement |
| Dessin de debug du culling de scène (cellules, chunks) | réglage | console | oui | |
| Visualisation des primitives occluses ou des boîtes testées | réglage | console | oui | rendu à l'écran |
| Vue figée (geler la visibilité) | action | console, éditeur | oui | non disponible en livraison |
| Capture de la prochaine mise à jour du culling | action | console | oui | pour débogueur GPU |
| Forcer la validation des allocations d'instances | réglage | console | oui | très lent |
| Ajout, retrait, déplacement de primitives (composants) | action | code, éditeur (placement) | non | pas d'API de commande unifiée ; passe par les objets de jeu |
| Inspecter les primitives de la scène côté rendu (liste, bornes, drapeaux) | lecture | outils de profilage, débogueur | non | pas d'interrogation de la scène de rendu par commande |
| Forcer le rechargement de toutes les commandes cachées | action | indirect (changement de réglage ou de lumière) | non | pas de commande directe |

Constat : presque tout est réglage par console, donc scriptable, mais **aucune action de scène de rendu** n'est exposée comme commande typée (ajouter, retirer, interroger une primitive côté rendu, vider le cache de commandes, lire le nombre de draws et d'instances d'une vue) ; la lecture de l'état se fait par statistiques d'outils ou par débogueur. Ce sont les trous à ne pas reproduire.

## 17. Lectures complémentaires du 5 décembre 2026 (DEC-290) : pyramide de profondeur, test d'occlusion par pyramide, historique d'occlusion

- **Construction de la pyramide.** Le premier niveau a la moitié de la taille de la vue arrondie à la puissance de deux supérieure (par défaut) ; les niveaux descendent jusqu'à un pixel, soit le logarithme entier de la plus grande dimension (au moins 1). Format : flottant 16 bits par défaut. Construction par calcul (réglage actif par défaut ; le chemin par pixels existe), par lots de quatre niveaux par dispatch ; la pyramide « la plus lointaine » et la « plus proche » sont deux textures séparées, parce que la plupart des usages n'en veulent qu'une et que les doubler ferait perdre du cache. Quand la plateforme limite les accès non ordonnés simultanés, le premier lot est réduit à trois niveaux. Elle peut aussi être construite en calcul asynchrone.
- **Test d'occlusion par pyramide (système sans requêtes).** Les boîtes des primitives sont écrites dans deux textures (centre, étendue) de 256 × 256, soit **65 536 primitives au plus par vue** ; une passe de pixels, un pixel par primitive, fait le test de champ de vision puis la comparaison du rectangle d'écran à la pyramide (niveau choisi selon la taille du rectangle `[à vérifier]`) ; la sortie est un pixel de 0 ou 1. Le résultat revient au CPU par relecture asynchrone et n'est valide que s'il porte le numéro de la frame attendue (sinon la frame est déclarée invalide et tout reste visible).
- **Historique d'occlusion par vue.** Pour chaque primitive : jusqu'à quatre requêtes en vol (une par frame tamponnée), les numéros de frame de ces requêtes, la dernière frame testée et considérée, le dernier instant où elle a été prouvée visible, la part de pixels visibles au dernier dessin. Nombre de frames tamponnées : une par défaut (valeur du code) ; le profil d'appareil iOS bas en demande deux ; sur mobile, une ou deux de plus pour ne pas bloquer. Les requêtes plus vieilles qu'une tolérance sont ignorées. Une primitive qui redevient candidate après cinq frames sans test garde deux frames de répit avec une boîte agrandie, pour éviter le clignotement à l'entrée dans le champ ; l'historique des primitives disparues est purgé toutes les six frames.
- **Pas lu ici.** Le détail du test de rectangle d'écran (choix du niveau de la pyramide) et le comportement des requêtes matérielles sur Metal au-delà de ce que `rhi` établit.
