# Spec — Texturing virtuel (textures virtuelles en streaming et textures virtuelles à l'exécution)

| | |
|---|---|
| **Chantier** | P10 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules de l'app de référence parcourus** | Renderer, RenderCore, Engine (sous-système Virtual Texturing), RHI (survol des usages), shaders du texturing virtuel |
| **Design associé** | `docs/specs/P10-rendu-avance/031-textures-virtuelles/003-textures-virtuelles-sommaire-et-validation.md` |

## 1. Périmètre

Cette spec décrit le Virtual Texturing de l'app de référence sous ses deux formes : les textures virtuelles « en streaming » (Streaming Virtual Texture), dont les tuiles sont lues sur disque, et les textures virtuelles « à l'exécution » (Runtime Virtual Texture), dont les pages sont rendues à la demande, par exemple pour le terrain. Elle couvre la table de pages et la texture d'indirection, le pool physique et son éviction, la taille des tuiles et leurs bordures, la boucle de rétroaction (le GPU signale les pages vues, le CPU les relit, les analyse et émet des requêtes), la production d'une page dans chaque variante, le coût d'échantillonnage dans un shader, le filtrage, les limites dures, l'articulation avec le streaming de textures classique, et le coût quand rien ne change.

Sont aussi vus, en survol : la table de pages adaptative (textures à très haute résolution), les lightmaps virtuelles, la peinture de maillage virtuelle et l'adaptateur de debug. Ils réutilisent le même cœur.

Renvois vers d'autres specs : le streaming de textures classique, la chaîne de cook et les E/S asynchrones relèvent de `assets-chargement-et-streaming` ; les lectures GPU vers CPU en général, les fences et les ressources RHI relèvent de `rhi` ; le graphe de rendu et l'ordre des passes relèvent de `render-graph` ; les permutations de shaders relèvent de `shaders-et-pipelines`.

Hors périmètre de lecture : OpenGL, Direct3D 11, consoles, mobiles (dont le trilinéaire manuel), XR, multi-GPU. Cibles : Metal d'abord, puis D3D12, puis Vulkan.

## 2. Rôle du système

Le texturing virtuel permet d'utiliser des textures dont la taille dépasse ce que la mémoire vidéo peut contenir, ou dont le contenu est produit à la volée, en ne gardant résidentes que les parties réellement visibles, à la résolution nécessaire. Ses responsabilités :

- ouvrir un espace d'adresses virtuelles et y allouer des textures virtuelles de taille arbitraire, rangées en tuiles ;
- maintenir un pool physique de pages (un atlas de tuiles en mémoire vidéo) et décider qui y reste ;
- tenir à jour, côté GPU, une table de pages qui traduit chaque position virtuelle en position physique ;
- faire signaler par le GPU, pendant le rendu normal, quelles pages sont échantillonnées et à quel niveau de détail ;
- relire ces signalements, les dédupliquer, les trier, les budgéter et les transformer en demandes de production ;
- faire produire chaque page par un producteur : lecture disque et décodage pour la variante streaming, rendu de la scène en vue orthographique pour la variante à l'exécution ;
- servir une version moins détaillée quand la page demandée n'est pas encore là, puis la remplacer sans à-coup visible ;
- s'adapter à la pression mémoire en dégradant le niveau de détail global avant de saturer le pool ;
- exposer des outils de diagnostic (statistiques, vidage d'état, visualisation).

Le reste du moteur dépend de lui pour : les matériaux qui échantillonnent des textures virtuelles, les textures très grandes (au-delà de la dimension maximale d'une texture ordinaire, la conversion est forcée), le terrain (Landscape) qui s'appuie sur la variante à l'exécution, les lightmaps, la peinture de maillage.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Virtual Texturing | Mémoire virtuelle de textures | Tout est logiciel : pas de ressources éparses matérielles. |
| Streaming Virtual Texture (SVT) | Texture virtuelle lue du disque | Données cuites hors ligne en tuiles. |
| Runtime Virtual Texture (RVT) | Texture virtuelle rendue à la demande | Pages produites en rendant la scène vue de dessus. |
| Adaptive Virtual Texture | Texture virtuelle dont la résolution maximale varie par zone | Sert aux RVT très grands ; alloue et libère des sous-textures selon la rétroaction. |
| Page / tuile | Carré de texels, unité de résidence | Tuile logique + bordure = page physique. |
| Table de pages | Texture d'indirection entière, une par espace | Une entrée par page virtuelle et par niveau de détail. |
| Texture d'indirection adaptative | Seconde indirection pour l'adaptatif | Choisit, par zone UV, quelle plage de table de pages lire. |
| Espace virtuel | Un espace d'adresses plus sa table de pages | Plusieurs textures y sont allouées ; nombre d'espaces borné. |
| Pool physique | Atlas de pages en mémoire vidéo | Un pool par combinaison de formats et de taille de tuile. |
| Rétroaction (feedback) | Liste des pages vues par le GPU | Écrite par les shaders de matériau, relue par le CPU. |
| Producteur | Source de données d'une texture virtuelle | Deux familles : disque, rendu. |
| Finalisation | Étape où les pages produites sont écrites dans le pool | Placée à un point précis de la frame, sans aléa de lecture/écriture. |
| Mise à jour continue | Reproduction d'une page déjà valide | Sert à masquer des pages périmées pour la variante à l'exécution. |
| Tuile verrouillée | Tuile qui ne peut pas être évincée | Le mip le plus grossier de chaque texture est verrouillé. |

## 4. Flux de bout en bout

### 4.1 Flux nominal : une page streamée, de l'écran au pixel

1. **Au chargement.** Une texture marquée « virtuelle » enregistre un producteur disque. Le cook l'a découpée en tuiles de 128 texels (valeur par défaut) avec une bordure de 4 texels cuite dans chaque tuile, rangées en ordre de Morton, en un chunk par niveau de détail tant que ce niveau mesure au moins 1024 texels de côté, tous les niveaux plus petits partageant le dernier chunk. Chaque couche porte son codec : quatre couleurs uniformes (noir, noir opaque, blanc, normale plate) ou des blocs bruts directement exploitables par le GPU. Un matériau qui l'utilise obtient une allocation dans un espace virtuel : un bloc d'adresses aligné, et, pour chaque producteur, les pools physiques correspondant à ses formats. Le plus petit niveau de détail de chaque texture est immédiatement verrouillé : il sera chargé en priorité maximale et ne sera jamais évincé.
2. **Début de frame (thread de rendu).** Le système prépare les ressources (création ou agrandissement de table de pages, mises à jour des textures adaptatives), applique les vidages de cache demandés, puis lance, sur un worker de priorité haute, une tâche « analyse + soumission ». En parallèle, le thread de rendu continue de préparer la vue.
3. **Pendant le rendu de la frame.** Chaque pixel shader qui échantillonne une texture virtuelle calcule le niveau de détail voulu à partir des dérivées d'UV, lit l'entrée de table de pages (une lecture entière sans filtrage), puis échantillonne le pool physique à l'adresse trouvée. Il empaquette aussi une requête : espace (4 bits), niveau (4 bits, décalé de 3 pour pouvoir exprimer « résolution virtuelle insuffisante »), coordonnées de page (12 bits chacune). Un seul pixel sur 16 par 16 (valeur par défaut, position jittérée à chaque frame sur une séquence à faible discrépance) écrit sa requête dans un tampon d'accumulation, au moyen d'un compteur atomique ; si plusieurs échantillons virtuels coexistent dans le matériau, un seul est retenu par pixel et par frame, en tournant d'une frame à l'autre. Si le tampon est plein, les requêtes en trop sont perdues.
4. **Fin de frame, côté GPU.** Si au moins une texture virtuelle existe, le tampon est dédupliqué par trois passes de calcul (arguments indirects, construction d'une table de hachage à sondage linéaire plafonné à 32 pas, compaction), ce qui produit une liste de couples (page, nombre de fois) dont la taille vaut au plus un seizième du tampon source, bornée à 16 entrées minimum et 16 384 maximum, arrondie à une puissance de deux. Cette liste est copiée vers un tampon de staging et une fence est écrite.
5. **Frames suivantes, côté CPU.** Au début d'une frame ultérieure, le système regarde si la fence du plus ancien transfert est franchie. Si oui, il mappe le résultat sans attente ; s'il y a trois transferts en attente ou plus, il en mappe jusqu'à huit d'un coup pour rattraper son retard, sinon un seul. L'analyse fusionne les entrées identiques consécutives, les insère dans une liste de pages uniques (capacité 8 192, collisions résolues par hachage ouvert) puis, dans la tâche asynchrone, chaque page unique est confrontée à la table des pages résidentes. Les requêtes issues d'un retour ancien de moins de trois frames sont ignorées, ainsi que celles qui ciblent une texture allouée depuis.
6. **Décision par page.** Page déjà résidente : on rafraîchit son âge dans la LRU. Page absente : on cherche la meilleure page résidente de niveau plus grossier ; si elle existe, la table de pages est mise à jour pour la servir en remplacement ; on émet aussi une requête de chargement au niveau demandé, plus des requêtes de « préchargement » de niveaux intermédiaires (jusqu'à deux niveaux plus fins que ce qui est présent) pour que quelque chose de moins flou arrive vite. Les requêtes sont dédupliquées (capacité 4 096 chargements) et pondérées par le nombre de pixels qui les ont demandées multiplié par le niveau (les niveaux grossiers passent avant).
7. **Tri et budgets.** Les requêtes sont triées par : verrouillées d'abord, puis streamées, puis priorité du producteur, puis priorité d'invalidation, puis poids. Elles sont tronquées aux budgets par frame, distincts pour les pages streamées (32 par défaut) et les pages à l'exécution (2 par défaut), plus une limite globale de pages produites (32). Les tuiles verrouillées échappent à tout budget.
8. **Production.** Pour chaque requête retenue, le système demande au producteur si la donnée est disponible. Pour le disque : le gestionnaire de streaming trouve le chunk, obtient (ou crée) le codec du chunk, émet une lecture asynchrone couvrant les couches voulues, puis lance une tâche de transcodage qui écrit directement dans un tampon de staging (une copie mémoire si le codec est brut ; remplissage uniforme sinon). Tant que ce n'est pas fini, le statut est « en cours », la page n'est ni allouée ni mappée.
9. **Allocation physique.** Quand la donnée est disponible, une page physique est prise au pool : le candidat est la page libre la moins récemment utilisée dont l'âge dépasse le seuil de péremption (15 frames par défaut). Si aucune n'est assez ancienne, la requête échoue et sera redemandée. La page évincée est démappée de toutes les tables, ses descendants retombent sur un ancêtre.
10. **Écriture dans le pool.** La page entre dans la file de finalisation. En fin de préparation de la frame, la copie du tampon de staging vers le pool est enregistrée comme une passe de copie du graphe de rendu ; le staging est libéré deux frames plus tard.
11. **Mise à jour de la table de pages.** Après finalisation, chaque nouveau mappage devient une série de quads dessinés dans la table de pages, un lot par niveau et par couche, avec un masque d'écriture sélectionnant le canal de la couche. Une page de niveau grossier écrit son entrée sur toute son empreinte à tous les niveaux plus fins non mappés, les descendants déjà mappés étant redessinés par-dessus (algorithme du peintre). Les entrées stockent le niveau et l'adresse physique, 0 signifiant « non mappé ».
12. **Dans la même frame**, les passes de matériau suivantes lisent la table à jour. La frame suivante, la page est visible.

### 4.2 Variante à l'exécution

Les étapes 2 à 7 sont identiques. À l'étape 8 le producteur renvoie « disponible » sans attente, sauf si la GPU Scene n'est pas prête (par exemple pendant un rendu de vignette hors scène), auquel cas il répond « saturé » et la requête sera retentée. À l'étape 10, la page n'est pas copiée : un lot de huit pages au plus est constitué, chaque page est rendue par une vue orthographique placée au-dessus du volume, regardant vers le bas, couvrant l'étendue UV de la page agrandie de la bordure ; les primitives qui écrivent dans cette texture sont dessinées avec une passe de maillage dédiée qui sort les attributs du matériau (couleur de base, normale, rugosité, spéculaire, masque, hauteur…) dans de un à trois rendus intermédiaires. Les pages sont ensuite compressées par un shader de calcul (BC, ou ETC2 / ASTC selon la plateforme) directement dans le pool lorsque la plateforme permet d'aliaser la vue de calcul sur le format bloc, sinon dans une texture de sortie copiée vers le pool. Cette variante peut échantillonner d'autres textures virtuelles pendant le rendu d'une page : la finalisation est donc coupée en deux phases, « rendu » (lecture seule du pool) puis « écriture » (écriture seule du pool).

Cas particulier des bas niveaux : un RVT peut avoir ses niveaux grossiers cuits en SVT, avec une redirection par niveau entre les deux producteurs ; l'invalidation ne touche alors que les niveaux rendus.

### 4.3 Flux « rien ne change »

Scène et caméra immobiles, toutes les pages visibles résidentes : le GPU écrit encore sa rétroaction à chaque frame (un pixel sur 256), la dédupliquer coûte encore ses trois passes, le transfert et la fence sont encore émis, le CPU mappe, analyse, retrouve chaque page unique dans la table et rafraîchit son âge dans la LRU. Aucune page n'est produite, aucune table de pages n'est dessinée. Seule la variante à l'exécution configurée en mise à jour continue reproduit, en pur gaspillage de budget, quelques pages valides choisies au hasard.

### 4.4 Flux d'invalidation (variante à l'exécution)

Un changement dans la scène (déplacement d'un objet qui écrit dans la texture) marque une zone sale. En début de frame, si une rétroaction est prête à être mappée, les rectangles sales sont convertis en région de texture ; les pages concernées, niveaux grossiers jusqu'à une limite, sont soit évincées (si elles n'ont pas servi depuis plus de huit frames), soit gardées mappées et ajoutées à une liste « à reproduire en priorité » : l'ancien contenu reste affiché jusqu'au remplacement, ce qui évite le clignotement de l'attente de rétroaction. Si plus de deux rectangles sont sales, un seul rectangle englobant est utilisé, sauf s'il porte une priorité d'invalidation élevée.

### 4.5 Chemins d'erreur

- Donnée absente ou chunk vide : statut « invalide », compté en statistique, jamais produit.
- Cache de fichiers saturé, budget mémoire de staging dépassé : statut « saturé », la requête est abandonnée cette frame et retentée plus tard ; les requêtes de haute priorité ne sont jamais étranglées.
- Pas de page physique libre assez ancienne : échec d'allocation compté ; si la requête portait sur une tuile verrouillée, elle est réinscrite pour la frame suivante.
- Erreur de décodage : la tuile est remplie en magenta et un message est journalisé.
- Liste de requêtes pleine : les requêtes en trop sont perdues cette frame ; les verrous sont réessayés.
- Texture sans racine mappée : le shader renvoie une couleur de repli constante, stockée dans l'uniforme de la texture, jusqu'à ce que la racine arrive.

### 4.6 Texture virtuelle adaptative, et ce qu'offre Metal (lus le 2026-12-05)

**Adaptative.** Une texture adaptative divise sa surface en une grille de zones. Une allocation « bas mips » couvre toujours toute la surface en basse résolution ; chaque zone peut, en plus, recevoir une allocation à plus haute résolution, qui est une texture virtuelle de la même famille mais d'un niveau plus fin, plus une indirection supplémentaire par zone. La croissance est déclenchée par la rétroaction : une demande pour un niveau plus fin que celui alloué est empaquetée avec l'adresse et la zone, traitée quelques frames plus tard (une demande qui touche une allocation de moins de trois frames est ignorée, parce que l'allocation vient d'être faite), et la zone passe à un niveau plus fin par crans de trois niveaux. **Au plus une allocation et une libération par frame.** À l'agrandissement, les pages déjà résidentes de l'ancienne allocation ne sont pas rechargées : leurs entrées sont **remappées** vers la nouvelle allocation avec un décalage de niveau, ce qui évite de reproduire les tuiles. La libération se fait par ancienneté de LRU : une allocation inutilisée depuis 1000 frames est libérée seulement si le pool physique est rempli à plus de 85 % (pour limiter le nombre de pages à remapper), et on force la libération quand la table de pages dépasse 75 % d'occupation. Une mise à jour de l'indirection par zone est mise en file et appliquée au début de la frame suivante. Piège : il existe au plus une texture adaptative par espace de table de pages (espace privé), ce qui multiplie les espaces de table de pages.

**Ce qu'offre Metal.** Dans le backend Metal, quatre capacités de la couche de matériel sont lues : verrouillage direct de la mémoire GPU (faux, par défaut de la couche), mise à jour d'une texture depuis un tampon (faux), aliasing de formats de vues pour l'écriture en compression directe (faux) et vues de texture (vrai par défaut). Le backend Metal n'écrit aucune des quatre. Conséquences lues : **la voie de tampon persistant n'existe pas** (les tuiles passent par un staging puis une mise à jour de texture), et **la compression directe vers le pool n'existe pas** (les pages rendues passent par une texture de sortie puis une copie) ; les vues de texture existent. Pour mémoire, Vulkan pose l'aliasing, et Direct3D 12 le pose seulement avec un tas de niveau supérieur à 1 et un GPU d'un fabricant précis.

**Relecture de la rétroaction sous Metal.** La relecture du tampon de rétroaction ne verrouille son tampon intermédiaire qu'**après avoir vérifié que la fence est franchie**. Or le verrouillage Metal d'un tampon intermédiaire dont la fence n'est pas prête **soumet tout et attend que le GPU soit entièrement inactif** : si un autre appelant verrouille sans vérifier, il bloque le thread de rendu jusqu'à ce que le GPU ait fini toute sa file. Le chemin du texturing virtuel est donc sûr, mais le contrat de la RHI sous Metal l'est moins que sous les autres backends (voir `rhi`).

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Enregistrement d'un producteur (description : tailles, couches, formats, priorité, couleur de repli, mises à jour continues) | Textures, RVT, lightmaps | À la création de la ressource | Une poignée générationnelle courte (22 bits d'index, 10 de génération) l'identifie. |
| entrée | Allocation d'une texture virtuelle (pile de couches ↔ producteurs) | Matériaux | À la création | Allocations dédupliquées par description ; destruction différée, par lots (5 par frame hors éditeur). |
| entrée | Rétroaction GPU | Passes de matériau (base pass et autres) | Chaque frame | Tampon + fence. |
| entrée | Requêtes explicites de tuiles | Interface utilisateur, préchargement, outils | À la demande | Traitées sans étranglement. |
| entrée | Invalidation de région | Composants RVT, adaptateur | Sur changement | Avec priorité optionnelle. |
| entrée | Réglages de budget et de qualité | Scalabilité, console | Continu | Les changements de pool ou de tailles recréent toutes les textures virtuelles. |
| sortie | Table de pages et pool physique | Shaders de matériau | Chaque frame | Textures externes au graphe, rendues lisibles. |
| sortie | Uniformes de texture virtuelle (adresse, tailles, bordure, repli) | Système de matériaux | À la compilation du matériau et à la mise à jour | Deux vecteurs de 128 bits pour la table, un par couche pour le physique. |
| sortie | Biais de mip global (quatre groupes) | Vue | Chaque frame | Résultat de la pression de résidence. |
| sortie | Statistiques, historiques, vidages | Outils | Continu | Voir section 16. |

Contrat attendu par les autres systèmes : un matériau peut échantillonner une texture virtuelle comme une texture 2D ordinaire, la qualité converge vers la résolution voulue sans que l'appelant intervienne, et le système ne bloque jamais le rendu pour une page manquante.

## 6. Modèle d'exécution

- **Thread de rendu** : possède tout l'état du système. La plupart des appels publics sont verrouillés par un mutex récursif unique ; pendant la mise à jour asynchrone, toute mutation externe (allocation, destruction, vidage) est interdite et vérifiée.
- **Worker haute priorité** : la tâche « analyse + soumission » du début de frame (mappage de la rétroaction, tri, budgets, demandes aux producteurs, mappages) tourne sur une liste de commandes de préparation. Elle est jointe avant que la finalisation des éléments dynamiques de la vue ne se termine ; à ce moment un drapeau d'abandon peut lui faire laisser tomber le travail non essentiel au-delà d'un temps minimal configuré. Des limites de temps cumulé optionnelles existent pour l'analyse et pour la soumission (désactivées par défaut).
- **Ordre dans la frame** : début de mise à jour (ressources, vidages, tâche asynchrone) → préparation de la vue → mise à jour de la GPU Scene → fin de mise à jour (jonction, démappage du tampon de rétroaction, seconde passe sur les tuiles verrouillées et demandées explicitement, ajout des mises à jour continues avec le budget restant, croissance éventuelle des pools) → finalisation (rendu des pages RVT, copies des pages streamées, mises à jour des tables) → rendu principal qui écrit la rétroaction → compaction et copie de la rétroaction.
- **Tâches annexes** : lecture disque asynchrone, transcodage par tâches du graphe de tâches normales, création des codecs de chunk par tâche.
- **Parallélisme impossible** : une seule tâche d'analyse par frame, séquentielle ; les structures de pool, de table et d'allocation sont mono-écrivain ; les passes de mise à jour de table sont une par niveau et par couche.
- **Points de synchronisation** : fence de rétroaction (jamais attendue), jonction de la tâche asynchrone, attente de transcodage lors d'une production forcée, attente de toutes les tâches d'un producteur à sa destruction, mutex du système et mutex de l'allocateur de tampons de staging.
- **Latence de bout en bout** : rétroaction écrite à la frame N, disponible au CPU au plus tôt N+1 (fence), ignorée si plus récente que trois frames par rapport au besoin d'allocation, produite à N+1 à N+3 pour un RVT, N+quelques-unes pour un SVT (E/S + transcodage + budget), visible dans la même frame que sa finalisation.

## 7. Mémoire

- **Pool physique** : un atlas par pool et par couche, côté en tuiles borné à 181 (le tas de pages libres tient sur 15 bits), taille de départ 64 Mo en l'absence de configuration pour le format, pouvant être mise à l'échelle par la scalabilité et croître d'au moins 4 Mo quand le pool est saturé (option). Plusieurs pools peuvent partager une même description ; le choix est aléatoire. L'adresse physique 0 est réservée.
- **Table de pages** : textures entières avec chaîne de mips, jusqu'à 4096 par 4096 pages, quatre couches par texture, taille alignée à 256 pages pour limiter les recréations, taille fixe pour un espace privé. Entrée sur 16 bits si le pool contient au plus 64 par 64 tuiles, sinon 32 bits.
- **Plafonds dimensionnels** : trois constantes de compilation, déclarées ensemble dans l'en-tête commun du texturing virtuel. 4096 pages par axe est le côté maximal de la table de pages (douze bits de logarithme, minimum 32) ; 16 est le nombre d'espaces de rétroaction ; 8 est le nombre maximal de couches allouables dans une même table de pages, c'est-à-dire d'un producteur ou d'une pile de couches dans un même espace. Les structures de description (producteurs, textures allouées, formats et couleurs de repli par couche, groupes physiques) sont dimensionnées sur ce plafond, et le code vérifie à l'enregistrement d'un producteur et à l'allocation que le nombre de couches ne le dépasse pas. Il se distingue des quatre couches par texture de table de pages ci-dessus : le plafond de huit couches compte donc au plus deux textures de table de pages [à vérifier].
- **Staging des SVT** : tuiles de taille alignée à 128 octets, regroupées en pages de 4 Mo ; plafond de 64 Mo avant étranglement ; mémoire GPU mappée de façon persistante quand le RHI le permet, sinon mémoire CPU suivie d'une mise à jour de texture. Libération différée de deux frames.
- **Par frame** : un allocateur linéaire concurrent est créé par mise à jour ; il héberge une liste de requêtes dont les tableaux sont dimensionnés au maximum (4 096 chargements, environ 8 000 mappages, autant de mappages directs, 4 096 mises à jour continues et allocations adaptatives) avec leurs tables de hachage statiques, et la liste de pages uniques (hachage de 16 384 cases à remplir de 1, tableaux de 8 192 pages, compteurs et ordre de tri). Les ensembles de tuiles à reproduire sont des tables de hachage dynamiques, convertis en tableaux à chaque soumission.
- **Données par page** : une entrée de pool de 8 octets (producteur, adresse locale 24 bits, niveau 4 bits, groupe 4 bits) plus des listes chaînées de mappages ; une entrée de table de pages virtuelle de 16 octets avec liens ; clés triées et adresses triées par couche pour l'expansion des mises à jour.
- **Codec et transcodage** : un codec par chunk et par texture, retiré après 120 frames d'inactivité quand leur nombre dépasse 100 ; une entrée de tâche par tuile en cours de transcodage, périmée après 60 frames sans prise en charge.
- **Indirections sur le chemin chaud** : trois lectures dépendantes par échantillon (table de pages, puis pool) côté GPU ; côté CPU, recherche par hachage dans la table (une par couche de table), puis recherche par hachage dans le pool, puis mise à jour du tas LRU.

## 8. Invariants

- **INV-1** L'adresse physique 0 et l'entrée de table 0 signifient « non mappé » ; aucune page réelle n'a l'adresse 0.
- **INV-2** Une page physique n'est mappée que pour un seul triplet (producteur, adresse locale, niveau) à la fois ; la même tuile locale ne peut pas être présente à deux adresses physiques.
- **INV-3** Tant qu'une texture virtuelle est allouée, les tuiles de son niveau le plus grossier sont verrouillées, donc résidentes ou en cours de chargement, jamais évincées.
- **INV-4** Une page de niveau grossier mappée recouvre, dans la table, toutes les zones plus fines non mappées : une lecture de table renvoie toujours la meilleure page disponible, sinon « non mappé ».
- **INV-5** Une page touchée dans la frame courante ou dans les derniers frames du seuil de péremption n'est jamais évincée ; à égalité d'âge, une page de niveau fin part avant son père.
- **INV-6** Le pool physique n'est écrit que pendant la phase de finalisation et lu seulement en dehors ; les pages produites ne sont visibles qu'après la mise à jour de la table dans la même finalisation.
- **INV-7** Une rétroaction vieille de plus de trois frames par rapport à l'allocation d'une texture ne peut pas déclencher de chargement pour cette texture.
- **INV-8** Toutes les tuiles verrouillées sont traitées avant les autres requêtes et ne sont soumises à aucun budget ; si elles ne peuvent pas être chargées cette frame, elles sont réessayées.
- **INV-9** Les pages d'une même pile de couches qui partagent un groupe physique ont les mêmes coordonnées physiques : une seule lecture de table suffit.
- **INV-10** Aucune mutation de l'ensemble des textures virtuelles n'a lieu pendant la mise à jour asynchrone.
- **INV-11** Les mises à jour continues et les reproductions de pages d'invalidation ne portent que sur des pages déjà mappées.

## 9. Cas limites et pièges

- **CL-1 Racine non chargée.** Un matériau qui échantillonne avant l'arrivée du niveau verrouillé reçoit la couleur de repli ; si la plateforme force le chargement synchrone des racines (cas de l'éditeur), la frame attend. Piège : un retard d'E/S apparaît comme un aplat de couleur, pas comme un flou.
- **CL-2 Nouvelle allocation sans rétroaction.** Une texture créée à la frame N n'a aucune rétroaction avant N+3 ; elle ne montre que sa racine. La table de pages d'un espace en cours d'agrandissement n'est pas mise à jour cette frame-là : des adresses invalides peuvent être échantillonnées.
- **CL-3 Rétroaction saturée ou perdue.** Si plus de huit transferts sont en attente, le plus ancien est jeté ; si le tampon est plein, les écritures en trop sont comptées puis perdues. Les pages ratées reviendront à la frame suivante, mais une scène très riche peut voir du flou persister.
- **CL-4 Plus de 16 espaces.** Au-delà du seizième espace virtuel, la rétroaction ne peut plus l'identifier (4 bits) : ses textures ne chargent plus rien, et un avertissement s'affiche.
- **CL-5 Pool trop petit.** Quand la résidence visible dépasse 95 %, un biais de mip global augmente progressivement (jusqu'à 4 niveaux) pour réduire la demande ; il est annulé si les pages verrouillées dépassent 65 % du pool, car aucun biais ne peut alors sauver la situation. Piège : ce biais est partagé par groupe de pools, donc une texture peut perdre en netteté à cause d'une autre.
- **CL-6 Fréquence de pages supérieure au budget.** Un saut de caméra ou une grande invalidation produit plus de pages que les deux envois autorisés par frame pour les RVT ; le remplissage dure plusieurs frames, avec des pages de repli de niveau grossier.
- **CL-7 Requêtes en retard périmées.** Une requête mise de côté peut viser un producteur détruit entre-temps ; elle est jetée silencieusement.
- **CL-8 Production forcée.** En éditeur (et si l'option est active), les tuiles verrouillées sont produites en attendant E/S et transcodage sur le thread de rendu.
- **CL-9 Textures non puissances de deux ou sans mips.** Le cook refuse ou convertit : les textures virtuelles exigent des mips et une taille compatible ; une texture dont la plus grande dimension dépasse la limite des textures ordinaires est convertie d'office.
- **CL-10 Matériau sans dérivées.** Hors pixel et calcul, le niveau vient seulement du biais global : pas d'estimation de détail, donc pas de rétroaction fiable.
- **CL-11 Bordures et anisotropie.** L'anisotropie matérielle est limitée à la largeur de bordure de la tuile ; au-delà, on échantillonnerait hors de la page.
- **CL-12 Alignement d'allocation.** Une texture virtuelle doit être alignée sur son niveau maximal dans l'espace d'adresses ; l'allocateur peut fragmenter. Une racine plus petite qu'une tuile dans une pile à couches de tailles différentes oblige à rogner le producteur le plus étroit.
- **CL-13 Changement de réglage de pool ou de tailles.** Toutes les textures virtuelles, tous les composants RVT et tous les caches de matériau sont recréés : accroc visible et pic de mémoire pendant la transition.
- **CL-14 Mises à jour continues.** Choisies au hasard parmi les pages vues, avec le budget restant, y compris sans changement de scène : non déterministe d'une exécution à l'autre.

## 10. Coûts observés

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Calcul de mip, lecture de table, empaquetage de requête dans chaque échantillon de matériau | travail GPU par pixel, indirection | Chaque pixel qui échantillonne une texture virtuelle | Résolution, nombre d'échantillons virtuels du matériau |
| Écriture atomique de rétroaction | atomique GPU | Un pixel sur 256, chaque frame | Résolution (taille du tampon ∝ pixels / 256 × 2) |
| Effacement du tampon de rétroaction et de la table de hachage, trois passes de compaction, copie, fence | passes GPU | Chaque frame dès qu'une texture virtuelle existe | Taille du tampon de rétroaction |
| Lecture par le CPU et fusion des doublons consécutifs | boucle CPU | Chaque frame où une rétroaction est prête | Taille de la liste compactée (≤ 16 384) |
| Recherche dans la table + mise à jour LRU de chaque page visible | hachage + tas | Chaque frame, y compris quand rien ne change | Nombre de pages uniques vues (≤ 8 192) |
| Parcours de toutes les pages du pool pour compter les visibles | travail inutile | Chaque frame, par pool | Taille du pool |
| Initialisation du hachage de 16 384 cases et des tableaux de liste de requêtes | mémoire / allocation | Chaque frame (deux listes) | Constante |
| Tri des requêtes et de la liste de pages | tri | Quand il y a des requêtes | Nombre de requêtes (≤ 4 096) |
| Lecture disque asynchrone d'une région couvrant les couches voulues | E/S | Par page streamée | Taille de tuile, nombre de couches (une couche inutile entre deux couches voulues est lue aussi) |
| Transcodage par tâche (copie ou remplissage), éventuellement inline sans tâche | CPU worker | Par page streamée | Nombre de pages, taille de tuile |
| Copie staging vers pool | passe de copie | Par lot de pages streamées | Pages par frame |
| Rendu d'une page RVT : vue orthographique, passe de maillage, compression de calcul | GPU, passe de rendu par page | Par page RVT produite | Densité de primitives du volume, taille de page (256 + 8 texels) |
| Mise à jour de la table de pages | quads, remplissage | Par page mappée ou démappée | Empreinte de la page à tous les niveaux plus fins |
| Attente de transcodage, attente de tâches à la destruction d'un producteur, jonction de la tâche asynchrone | verrou / attente | Production forcée, destruction, fin de préparation de vue | Retard de E/S |
| Mutex global du système | verrou | Appels publics | Nombre d'appelants |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `VTX-F1` | Chaîne de rétroaction entièrement rejouée à chaque frame, même quand tout est stable | Écriture de rétroaction dans tous les matériaux, effacement, trois passes de compaction, copie, fence, mappage, analyse CPU de toutes les pages vues, rafraîchissement LRU page par page, sans détection de « rien n'a changé » | Coût constant, en CPU et en GPU, proportionnel à la taille d'écran et au nombre de pages vues, payé par une scène immobile | D16 | haute |
| `VTX-F2` | Balayage complet du pool à chaque frame | Le calcul de résidence visible parcourt toutes les pages de chaque pool pour décider du biais de mip | Coût linéaire en taille de pool sans lien avec l'activité | D16 | moyenne |
| `VTX-F3` | Mise à jour continue aléatoire de pages valides | Pages choisies au hasard pour masquer les pages périmées de la variante à l'exécution, consomme le budget restant | Travail sans besoin, résultat non déterministe | D16 | basse |
| `VTX-F4` | Reconstruction de grosses structures à chaque frame | Listes de requêtes et de pages dimensionnées au maximum, hachages remplis, ensembles dynamiques convertis en tableaux, tableaux de tâches de production | Allocations et initialisations répétées dans la boucle de frame | D4 | moyenne |
| `VTX-F5` | Attentes bloquantes sur le thread de rendu | Production forcée (éditeur, tuiles verrouillées), attente de transcodage lors de la récupération du résultat, attente à la destruction d'un producteur, jonction de la tâche asynchrone avant la finalisation de la vue | Cassures de rythme quand l'E/S ou le transcodage retarde ; le drapeau d'abandon ne fait que limiter la casse | D13 | haute |
| `VTX-F6` | Latence de rétroaction et pages floues | Retard structurel : fence, jusqu'à trois frames de rétention, délai de trois frames avant l'analyse, budget de pages, production en plusieurs frames ; solution de repli = mip plus grossier | Flou ou aplat visible aux changements de vue rapides ; le préchargement de niveaux intermédiaires ne fait qu'atténuer | hors liste | haute |
| `VTX-F7` | Budgets par comptage fixe de pages, indépendants du coût réel | Un nombre de pages par frame, sans tenir compte du coût GPU d'une page RVT ni de la place restante dans la frame | Sous-utilisation quand la frame est légère (remplissage lent) ou dépassement quand les pages sont chères | hors liste | moyenne |
| `VTX-F8` | Pertes silencieuses de rétroaction et de requêtes | Anneau de huit transferts qui écrase le plus ancien, tampon d'accumulation plein, listes de capacité fixe (8 192 pages, 4 096 chargements), seize espaces de rétroaction | Comportement dégradé sans signal exploitable en dehors de compteurs de debug ; des textures peuvent ne jamais charger | hors liste | moyenne |
| `VTX-F9` | État du système mono-écrivain et verrouillé globalement | Un mutex récursif pour tous les appels publics, une seule tâche d'analyse, structures non partagées | Impossible de paralléliser l'analyse ou la production ; contention si plusieurs threads allouent | D2 | moyenne |
| `VTX-F10` | Mise à jour de table différée après réallocation | Une table de pages en cours de recréation n'est pas mise à jour dans la frame ; le système ne tient pas compte du report | Adresses invalides échantillonnées au premier usage d'une nouvelle texture | hors liste | basse |
| `VTX-F11` | Matrice de variantes de shader d'échantillonnage | Une ou deux tables de pages, échantillonnage ordinaire / par gradients / à niveau fixe, indirection adaptative, rétroaction ou non, anisotropie, trilinéaire manuel, plus les dépaquetages par format de couche | Explosion des permutations de matériau et des compilations | D6 | moyenne |
| `VTX-F12` | Adaptatif : un changement de niveau fait un remappage page par page et plafonne à une allocation par frame | remappage de chaque page résidente, une allocation et une libération par frame au plus, délai de trois frames | une zone qui doit passer de la basse à la haute résolution attend plusieurs frames pendant un déplacement rapide ; la libération forcée à 75 % d'occupation peut provoquer un va-et-vient | D13 | moyenne |
| `VTX-F13` | Sous Metal, ni tampon persistant ni compression directe | les quatre capacités lues sont toutes absentes du backend ; un verrouillage de tampon intermédiaire dont la fence n'est pas prête bloque jusqu'à la fin de toute la file GPU | copie supplémentaire par tuile et par page rendue, et un risque de blocage de tout le GPU si un appelant oublie de vérifier la fence | D13 | moyenne |
| `VTX-F12` | Reconstruction complète lors d'un changement de réglage | Changer taille de pool, échelle, tailles de tuile ou nombre de tuiles RVT recrée toutes les ressources virtuelles | Accroc, pic de mémoire, rechargement de tout le contenu ; le cook doit aussi être refait pour changer la taille de tuile cuite | D10 | moyenne |
| `VTX-F13` | Filtrage trilinéaire remplacé par un bruit de sélection de mip | Un seul niveau échantillonné par pixel, choisi avec un bruit entrelacé dans le temps | Bruit visible sans lissage temporel ; image instable en pause ou en capture | hors liste | basse |
| `VTX-F14` | Surcoût mémoire des bordures et tuiles figées par le cook | Chaque tuile cuite contient une bordure (4 texels par défaut : environ 13 % de texels en plus pour une tuile de 128) ; taille de tuile et bordure choisies à la cuisson, pas modifiables à l'exécution | Gaspillage mémoire et disque ; rigidité | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Rétroaction fondée sur des pixels échantillonnés à l'écran.** Elle dépend de la résolution, jette des requêtes sans le dire et met plusieurs frames à répondre. Raison historique : il fallait un signal sans lancer de calcul CPU de visibilité. Un moteur neuf peut déduire une partie des pages utiles d'une autre source (visibilité, projection de la scène) et réserver le signal GPU aux cas de précision.
- **Tampon de requêtes dimensionné au maximum et reconstruit à chaque frame.** Raison : simplicité et absence de réallocation dynamique ; l'état aurait pu persister d'une frame à l'autre.
- **Verrouillage du plus petit niveau de chaque texture par comptage de références et par adresse.** Raison : garantir un repli ; il produit un travail proportionnel au nombre de textures allouées, pas à leur utilité.
- **Production forcée et synchrone de tuiles en éditeur.** Raison : qualité maximale pour les opérations de cuisson ; c'est un chemin différent du chemin d'exécution, donc non testé de la même façon.
- **Table de pages sur 16 ou 32 bits selon la taille du pool, avec choix aléatoire entre pools équivalents.** Raison : économiser de la mémoire de table ; coûte une complexité d'espaces multiples et de plafonds (16 espaces).
- **Mise à jour continue aléatoire.** Raison : cacher des rendus périmés faute d'un suivi précis de ce qui est sale ; un suivi par version éviterait le tirage au sort.
- **Filtrage trilinéaire remplacé par bruit stochastique.** Raison : une seule lecture de table et un seul échantillon ; dépend de l'anticrénelage temporel pour être acceptable.
- **Limitation à 4096 pages par axe et à des identifiants d'espace sur 4 bits.** Raison : tenir dans un mot de 32 bits de rétroaction.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Une seule abstraction de producteur**, avec « demander » puis « produire » et un statut en quatre valeurs (invalide, saturé, en cours, disponible) : elle permet de brancher le disque, le rendu, le procédural, et de rediriger par niveau entre deux sources.
- **Fallback gracieux** : toujours servir la meilleure page résidente de niveau plus grossier, jamais de trou ; la racine verrouillée garantit un résultat ; la couleur de repli couvre le tout début.
- **Séparation lecture / écriture à la finalisation**, qui permet à une page de lire d'autres textures virtuelles sans aléa.
- **Gestion des priorités et des budgets distincts** pour les pages streamées (E/S asynchrone à lancer tôt) et les pages rendues (coût GPU) ; tuiles verrouillées hors budget ; priorité d'invalidation pour la réactivité.
- **LRU avec clé (âge, niveau)** : les parents survivent aux enfants, ce qui rend l'éviction cohérente avec le repli.
- **Biais de mip adaptatif selon la résidence**, avec garde-fou sur les pages verrouillées : dégrade en douceur au lieu de saturer.
- **Format disque lisible sans désérialisation** : tuiles prêtes pour le GPU, bordures cuites, offsets compacts quand les tailles sont fixes, copie mémoire directe vers un tampon mappé quand c'est possible. C'est la bonne direction pour D13.
- **Rétroaction compactée sur le GPU** avant le transfert : on ne relit que des couples (page, nombre), pas une image.
- **Relecture asynchrone par fence, sans attente.**
- **Outillage de diagnostic riche** : statistiques par frame, vue de résidence, visualisation des niveaux de mip par couleur sur les bordures, vidages de pools, historique du biais, export de l'allocateur, flux de requêtes enregistrable puis rejouable.
- **Invalidation de région avec maintien des pages visibles** jusqu'à leur remplacement, pour éviter le clignotement.
- **Adaptatif pour les très grandes surfaces** : remappage direct des entrées de table au lieu de reproduire les pages quand la résolution change.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1** Un échantillon de texture virtuelle doit se comporter comme une texture ordinaire pour l'appelant, avec repli garanti sur un niveau plus grossier ou une couleur constante.
- **EX-2** Aucune lecture GPU vers CPU ne doit bloquer le thread de rendu ni la boucle de frame ; toute attente sur E/S ou transcodage est interdite sur le chemin d'une frame (D13).
- **EX-3** Une scène immobile doit avoir un coût CPU et GPU quasi nul pour ce système : aucun balayage de pool, aucune relecture ni analyse de rétroaction si rien n'a changé (D16). Le design doit définir ce qu'est « rien n'a changé ».
- **EX-4** Aucune allocation dans le chemin de frame : listes de requêtes, ensembles de tuiles et tâches de production en mémoire préallouée ou arène par frame, vérifié par test (D4).
- **EX-5** Les capacités plafonnées (requêtes, pages uniques, transferts en vol, espaces) doivent dégrader en douceur et exposer leur saturation de façon lisible, jamais silencieuse.
- **EX-6** Les budgets de production doivent tenir compte de la nature de la page (E/S contre rendu) et de leur coût, et être réglables à chaud.
- **EX-7** Le plus petit niveau de chaque texture virtuelle doit rester résident ; son traitement doit être prioritaire et sans budget.
- **EX-8** Le pool physique ne doit être écrit qu'à un point défini de la frame, et la table de pages doit être cohérente avec le pool au moment où les matériaux la lisent.
- **EX-9** L'éviction doit préserver la cohérence du repli : un parent ne part pas avant ses enfants, et une page vue récemment n'est pas évincée.
- **EX-10** La pression mémoire doit se traduire par une dégradation progressive de la résolution, pas par un échec de chargement ni une chute de frame.
- **EX-11** L'invalidation d'une zone d'une texture produite à l'exécution doit conserver l'ancien contenu visible jusqu'au remplacement et accepter une priorité.
- **EX-12** Le format de tuile sur disque doit permettre une lecture asynchrone puis un transfert direct vers le GPU, sans désérialisation ni recopie intermédiaire évitable (D13).
- **EX-13** Toutes les actions et tous les états de la section 16 doivent être accessibles sans interface graphique et par un même canal programmable.
- **EX-14** Les deux variantes (disque, rendu) doivent passer par la même interface de producteur et partager espaces, pools, rétroaction et budgets.

### Questions

- **Q-1** Quelle source de besoin remplace ou complète la rétroaction à pixels échantillonnés : visibilité CPU, rétroaction GPU plus fine, prédiction par mouvement de caméra ? Comment mesurer le retard acceptable entre besoin et disponibilité ?
- **Q-2** Comment définir et détecter l'état stable pour que la chaîne de rétroaction s'arrête (ou ralentisse) ? Que se passe-t-il quand la caméra reprend ?
- **Q-3** Faut-il encore une table de pages en texture, ou une indirection plus économe (adresses de pages en arbre, ressources éparses matérielles si Metal, D3D12 et Vulkan les offrent de façon comparable) ? Quel coût de portabilité ?
- **Q-4** Quels plafonds dimensionnels garder (4096 pages par axe, 8 couches, 16 espaces) et comment les faire évoluer sans casser le format de requête ? Leur origine est décrite en section 7.
- **Q-5** Les tailles de tuile et de bordure doivent-elles rester figées par le cook, ou être liées à une famille de formats avec plusieurs variantes ?
- **Q-6** Comment répartir le budget de production entre E/S et rendu de pages, et comment l'adosser à un temps de frame plutôt qu'à un nombre de pages ?
- **Q-7** L'analyse de rétroaction doit-elle devenir parallèle ? Quelles structures (liste de pages uniques, table des pages résidentes) supportent cela sans verrou ?
- **Q-8** Quelle articulation avec le streaming de textures classique : un seul gestionnaire de résidence pour les deux, ou deux mécanismes distincts qui se partagent un budget mémoire GPU ?
- **Q-9** Comment filtrer sans bruit : trilinéaire explicite par deux lectures, ou bruit + lissage temporel ? Avec quelles contraintes sur les bordures pour l'anisotropie ?
- **Q-10** La production de pages RVT par rendu de scène doit-elle passer par un rendu piloté par le GPU, et peut-elle partager ses résultats avec d'autres systèmes (par exemple le terrain) ?
- **Q-11** Comment garantir que la couleur de repli de départ ne soit jamais visible (préchargement des racines à l'enregistrement, ou attente de résidence avant le premier rendu) ?
- **Q-12** Quelle granularité de suivi des zones sales pour supprimer la mise à jour continue aléatoire ?
- **Q-13** Comment rendre la croissance d'une texture adaptative plus rapide qu'une allocation par frame sans multiplier les remappages ? Quelle règle de libération évite le va-et-vient près du seuil d'occupation (VTX-F12) ?
- **Q-14** Sous Metal, comment transférer les tuiles sans tampon persistant ni compression directe : copie par la file de transfert, ressources éparses matérielles (à vérifier dans la documentation Apple), ou tampons de travail partagés ?

## 15. Limites de cette spec

- **Lu en profondeur** : système central (frame, rétroaction, analyse, budgets, soumission, pools, tables, espaces, allocateur), producteur disque (E/S, codec, transcodage, staging, upload), producteur à l'exécution (description, rendu de page, compression, invalidation), format disque, shaders d'échantillonnage et de compaction.
- **Survol** : lightmaps virtuelles ; peinture de maillage ; adaptateur de debug ; cache de chunks dans le cache de données dérivées (éditeur) ; outil d'enregistrement de requêtes. La texture virtuelle adaptative est comblée le 2026-12-05 (4.6).
- **Non lu** : génération des permutations de shaders côté matériaux ; textures virtuelles de cache de matériau et collections de textures virtuelles ; chemins de rendu de vignettes.
- Comblé le 2026-12-05 (4.6) : sous Metal, la voie de tampon persistant, la mise à jour depuis un tampon et l'aliasing de format sont absentes (aucune des capacités n'est posée par le backend) ; la voie de repli est donc la seule.
- Comblé le 2026-12-05 (4.6) : la relecture de la rétroaction ne verrouille qu'après sondage de la fence ; le verrouillage Metal d'une fence non prête bloquerait jusqu'à l'inactivité du GPU. Le coût du sondage lui-même n'est pas mesuré.
- Les coûts sont des constats de lecture, aucune mesure.
- Dépend d'autres specs : E/S asynchrones et streaming classique (`assets-chargement-et-streaming`), fences et lectures GPU (`rhi`), graphe de rendu (`render-graph`), permutations de shaders (`shaders-et-pipelines`).

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`. Les noms de commandes ne sont pas recopiés ; les actions sont décrites par ce qu'elles font.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Vider tout le cache de pages (avec re-production des tuiles verrouillées) | action | console | oui | Différé au début de frame suivante. |
| Vider et éjecter aussi le cache de fichiers du disque | action | console | oui | Pour reproduire un démarrage à froid. |
| Recréer de force les pools physiques | action | console | oui | Provoque la recréation de toutes les textures virtuelles. |
| Vider l'état du système (espaces, allocations, producteurs) | lecture | console | oui | Sortie texte dans le journal. |
| Lister les pools physiques et leur occupation | lecture | console | oui | Sortie texte. |
| Vider l'usage détaillé des pools par producteur | lecture | console | oui | Sortie texte. |
| Exporter des images de l'allocateur d'espaces d'adresses | action | console (éditeur) | oui | Éditeur seulement. |
| Afficher la résidence des pools en surimpression et ses notifications | réglage | console, indicateur d'affichage | partiel | Rendu à l'écran ; pas de sortie structurée. |
| Visualiser le niveau de détail demandé et l'état des pages | réglage | indicateur d'affichage éditeur, console | partiel | Nécessite un matériau de debug. |
| Colorer les bordures des tuiles par niveau (ou un niveau unique) | réglage | console | oui | Recrée le cache ; écrit dans les tuiles. |
| Surligner en rose les erreurs de décodage | réglage | console | oui | Vide le cache. |
| Statistiques par groupe (comptes de pages, budgets, mémoire, E/S, temps) | lecture | commande de statistiques, CSV, traces | oui | CSV et traces exportables ; groupes dédiés. |
| Activer ou désactiver la rétroaction, la production sur rétroaction, le rejeu | réglage | console | oui | Utile pour isoler un problème. |
| Forcer la mise à jour continue de toutes les textures virtuelles | réglage | console | oui | |
| Régler les budgets (envois par frame par variante, pages produites, mises à jour continues, temps d'analyse, temps de soumission, abandon anticipé) | réglage | console, échelles de scalabilité | oui | Valeurs séparées éditeur / jeu. |
| Régler le seuil de péremption des pages et la latence de rétroaction | réglage | console | oui | |
| Régler la mémoire de staging et le nombre de requêtes d'envoi en vol | réglage | console | oui | |
| Régler la taille et la croissance automatique des pools, l'échelle de taille | réglage | console, réglages du projet | partiel | Les tailles par format sont dans un fichier de réglages du projet, éditable en texte ou via l'éditeur. |
| Régler les bornes du biais de mip de résidence | réglage | console | oui | |
| Choisir le mode de table de pages (16 ou 32 bits) | réglage | console | oui | Recrée. |
| Régler la taille de tuile et de bordure à la cuisson | réglage | console, éditeur | partiel | Nécessite de recuire. |
| Choisir si une texture est virtuelle ; priorité de streaming | réglage | éditeur (propriétés de la texture), cook | non | Aucun accès autre que l'asset ; pas de commande. |
| Propriétés d'un RVT (taille en tuiles, taille et bordure, type de contenu, compression, priorité, adaptatif, mise à jour continue, bas mips retirés) | réglage | éditeur, script visuel en lecture | non | Pas de console ni d'API distante. |
| Construire les bas mips en streaming d'un RVT | action | éditeur (bouton du composant) | non | Éditeur seulement. |
| Invalider une zone d'un RVT | action | script visuel, code | oui (script) | Avec priorité optionnelle. |
| Précharger une zone d'un RVT à un niveau donné | action | script visuel, code | oui (script) | |
| Demander des tuiles d'une texture à une taille d'écran (interface utilisateur) | action | code seulement | non | Trou : pas de commande. |
| Enregistrer puis rejouer les requêtes de pages observées | action | éditeur, code | partiel | Enregistrement éditeur seulement. |
| Capturer une image de débogage du rendu des pages RVT | action | console | oui | Dépend d'un outil de capture externe. |
| Choix du type de matériau et des formats compressés RVT par plateforme | réglage | console en lecture seule (démarrage), réglages du projet | partiel | Pas modifiable à chaud. |
| Activer le texturing virtuel pour le projet | réglage | réglages du projet | partiel | Lu à la cuisson et au démarrage ; redémarrage nécessaire. |

Trous à ne pas reproduire : l'état d'occupation des pools n'est lisible que par vidages de texte et surimpressions ; les propriétés d'un RVT et le choix « texture virtuelle ou non » ne sont accessibles qu'en éditeur ; aucune API distante ; la demande directe de tuiles n'est accessible que par code.
