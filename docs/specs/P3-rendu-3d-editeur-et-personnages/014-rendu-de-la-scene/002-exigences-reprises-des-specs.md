# Rendu de la scène — 2. Exigences reprises des specs
Index : [Sommaire et validation](001-renderer-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### `renderer-scene-et-culling.md` : les treize exigences

| Exigence | Prise en compte |
|----------|-----------------|
| EX-1 scène et caméra immobiles : coût quasi nul, travail selon ce qui change | §3.17 : empreintes des passes, sortie de vue gardée, aucune passe soumise ; mises à jour par différences (§3.5) ; caméra qui bouge sur scène immobile : rien d'envoyé à la carte, processeur constant |
| EX-2 notifications regroupées, typées, appliquées à un point unique, ensembles avant/après pour les extensions | §3.4 : deux canaux de publication du module, par pas, enregistrements typés (ajout, retrait, changement de maillage, de matières, de drapeaux ; placement à l'ajout) ; pris en un seul point de l'image, une fois par appareil et par pas (`SceneIntake`, §3.5) ; les abonnés (ombres de P3c, géométrie virtualisée) lisent le **journal des changements de scène** de l'image (`SceneChangeLog`, §3.21) |
| EX-3 mise à jour en parallèle, sans allocation, gros lots compris | §3.5 : places prises par plages d'un coup, remplissage parallèle (les unités de la passe découpable `scene_upload`), capacités réservées aux points de service avec une marge ; une arrivée qui dépasse la marge reçoit une **place d'attente** et ne perd rien (§3.5) |
| EX-4 grain de mise à jour : transformation, données d'instance, divers séparés ; seules les instances changées | §3.5 : trois sortes d'enregistrements séparées (placement 64 octets par pas, fiche fixe 32 octets, jeu de matières dans la fiche), chacune à son grain |
| EX-5 représentation persistante, allocation par plages avec consolidation, croissance sans copie intégrale, limites explicites | §3.5, §6 : tableaux en blocs de la carte qui croissent par blocs ajoutés (jamais recopiés), plages de `RangeBuffer` (`gpu.md`) pour les maillages ; limites lisibles par `render.scene.get` (Q-11) |
| EX-6 coût du culling borné, pas de balayage linéaire d'une grande scène | §3.10 : blocs d'instances immobiles (une boîte par bloc, testée d'abord) et liste des mobiles ; parcours par niveaux |
| EX-7 rendu piloté par la carte ; ce qui reste au processeur listé et justifié | §3.13 : liste des dessins, leur nombre et les instances choisis par la carte ; ce qui reste au processeur : table §5 (« Ce que fait encore le processeur ») |
| EX-8 identifiant stable de primitive, utilisable par la carte et les extensions | §3.5 : `InstanceSlot`, stable de l'ajout au retrait ; l'entité reste la clé publique ; la table entité → place vit sur la carte |
| EX-9 commandes de la géométrie statique en cache, invalidation ciblée | §3.13 : il n'y a plus de commande par objet à cacher ; les groupes de tramage sont fixes et déclarés au chargement ; un changement global (un réglage) recompile la forme d'une vue en fond (`render-graph.md` §3.7), jamais la scène |
| EX-10 occlusion à latence documentée, conservatrice, jamais bloquante | §3.10 : latence zéro, conservatrice par construction, aucune lecture |
| EX-11 niveau de détail déterministe, stable, forçable par objet, par vue, globalement | §3.12 |
| EX-12 interface avec la géométrie virtualisée limitée | §3.21 : même table des vues, mêmes blocs, même journal des changements, même format de paquet ; aucune exclusion à part |
| EX-13 compteurs lisibles et pilotables à chaque étape | §3.10 (compteurs de l'élimination), §9 (`render.cull.stats`, `render.scene.get`) |

### Les onze questions

| Question | Réponse |
|----------|---------|
| Q-1 structure de visibilité, part sur la carte | **Aucune visibilité par objet sur le processeur.** Sur la carte : blocs d'instances immobiles (boîte par bloc) et liste des mobiles ; puis instance, puis paquet de triangles ; la visibilité « par primitive » disparaît au profit de l'instance et du paquet (§3.10) |
| Q-2 frontière statique et dynamique | **Supprimée** : tous les objets sont persistants dans la scène de la carte ; « immobile » et « mobile » ne changent que la place dans la hiérarchie d'élimination et la réserve d'interpolation, jamais le chemin de dessin ; la géométrie faite à chaque image (lignes de débogage, aides) passe par les dessins d'aide (§3.18) |
| Q-3 jusqu'où piloter par la carte sur Metal | Niveau 1 de `gpu.md` partout (dessin indirect à compte écrit par la carte) ; il suffit, puisque le nombre de dessins est fixe et petit (§3.13) ; shaders de maillage : lancement direct sur Apple8 ; indirect là où la **famille** le porte (Apple9 et plus) : l'appel `drawMeshThreadgroups(indirectBuffer:…)` existe depuis macOS 13 et iOS 16 (Metal 3 ; et sous Metal 4 depuis macOS 26), la porte est la famille de la carte ; niveau 2 et graphes de travail : non requis, module éteint de `gpu.md` |
| Q-4 grain de saleté, disposition mémoire | Par sorte d'enregistrement (Q-4 ⇒ EX-4) ; disposition en structures de tableaux : dernier état publié (52 octets : position en deux flottants, rotation, échelle), fiche fixe (32 octets), réserve des mobiles (K états datés), historiques de vue (bits et niveau) ; précision étendue autour de la caméra par la soustraction des parties hautes (§3.5, §3.8, §6) |
| Q-5 comment notifier, que devient le représentant de rendu | Par les **marques de ligne** de l'ECS et le journal de structure, lus par un système d'extraction du module à la publication du pas (§3.4) ; **le représentant disparaît** : un composant est une donnée, la scène de la carte est un jeu de tableaux plats, aucun objet par instance côté rendu |
| Q-6 système d'occlusion, latence, apparitions | **Deux phases sur la carte, à partir des bits de visibilité de l'image d'avant et de la pyramide de l'image courante** : latence zéro, aucune boîte élargie, aucune heuristique (§3.10) |
| Q-7 politique de niveau de détail | Erreur projetée en pixels, plus grand axe de l'échelle (leçon D-5 de Trillion3D), marge de montée et de descente, forçage par instance, vue et global ; fondu tramé réservé, éteint par défaut ; grain : l'instance en P3, le paquet en P10 (§3.12) |
| Q-8 fusion par clé stable, tri | Les dessins sont **groupés par clé de tramage stable** (le groupe), par un tri par comptage sur la carte, sans exiger que des commandes soient voisines ; l'opaque n'a pas d'ordre (la profondeur tranche) ; l'ordre du translucide (P3c) se fera par un tri par base sur la carte (`gpu.md` §3.15) (§3.13) |
| Q-9 unité de parallélisme, recouvrement | Processeur : plages de places pour les ajouts en masse (§3.5) ; carte : blocs, instances, paquets (§3.10) ; recouvrement avec l'image d'avant : par les étages de `frame.md` (pas N+1, image N, carte N-1) et par l'absence de toute lecture attendue |
| Q-10 combien de vues, partage avec la géométrie virtualisée | Une **table des vues** par image, sans nombre écrit (`render.views.max_per_image`, défaut lu de la mémoire) ; sortes : principale, éditeur, capture, œil, mur, ombre (P3c) ; la géométrie virtualisée lira la même table (§3.8) |
| Q-11 limites, saturation | Places d'instance jusqu'à 2³² − 2 (le budget mémoire borne d'abord) ; paquets visibles par vue et par image selon la règle de la liste visible (§3.14 : borne `B`, 2²⁵ au défaut ; débordement possible avant `rendu-niveaux`, compté et dit) ; saturation : la scène grandit au point de service ; à défaut, le détail de la vue grossit avec une marge et le compteur le dit ; un ajout au-delà du budget est refusé avec son code (`render.scene_over_budget`), jamais perdu en silence (§3.5, §3.10) |

### `renderer-shading-et-eclairage.md` : ce que le renderer porte

| Exigence ou question | Réponse ici, ou renvoi |
|----------------------|------------------------|
| EX-1 dépendances explicites, ajouter une étape ne change pas les autres | §3.9 : sections nommées et ancres du graphe ; le contenu, `eclairage.md` |
| EX-5 rien de recalculé quand rien ne change | §3.17 pour la géométrie ; la lumière, `eclairage.md` |
| EX-6 aucune allocation par image | §6 (géométrie) ; essai `image_allocates_nothing_once_warm` |
| EX-7 coût processeur du shading indépendant du nombre de matières | §3.14 : le tampon de visibilité ne connaît pas les matières ; le classement, `eclairage.md` |
| EX-9 aucune compilation en jeu, repli défini | §3.13 : groupes de tramage déclarés au chargement, avec leur variante à branchements et la matière neutre (`shaders-et-pipelines.md` §3.9) |
| EX-13 alternative Metal à tout ce qui suppose des groupes pré-enregistrés ou des graphes de travail | §3.13 : rien n'en dépend ; dessin indirect à compte sur les trois API (Metal : `gpu.md` P-1) |
| Q-1 tout l'opaque par le tampon de visibilité ? | **Oui**, pour toute surface opaque ou découpée ; les cheveux, l'eau et le verre ont leur place réservée (§3.21) |
| Q-9 calcul asynchrone sur Metal | Les passes d'élimination et la pyramide sont marquées `async_candidate` ; la table de politique de `render-graph.md` décide ; sous Metal, replié par défaut (B-GPU-3) |
| Q-10 ordre de frame sans variantes non essayées | Le graphe de rendu compile l'ordre (`render-graph.md` §3.8) ; les sections de §3.9 sont des ancres |
| Q-11 un G-buffer ou une variante pour cartes à tuiles | Côté géométrie : le tampon de visibilité partout ; un chemin « G-buffer en tuile » est à `eclairage.md`, départagé par B2 (étude des matières) ; ce design lui laisse un groupe de tramage par classe de matière (§3.13, §13.1) |
| Les autres (EX-2 à EX-4, EX-8, EX-10 à EX-12, EX-14 ; Q-2 à Q-8, Q-12) | `eclairage.md` |

### Ce que les autres designs demandent à celui-ci

| Demande | Source | Réponse |
|---------|--------|---------|
| lire la caméra par l'adresse de son bloc de l'image, dans toute passe qui la lit | `presentation.md` §13.6, `render-graph.md` §13.6 | §3.8 : un bloc de caméra par vue ; la passe `view_setup` en tire tout ce que les autres lisent ; aucune passe ne copie la caméra |
| une empreinte par passe ; la vue de l'éditeur exportée `keeps_output` ; historiques par `history` ; étage du pipeline qui lit ; pipelines déclarés ; `async_candidate` | `render-graph.md` §13.6 | §3.9, §3.17, §3.20 ; l'état d'une vue d'une image à l'autre (bits de visibilité, niveau retenu, τ et matrices d'avant) est fait d'**historiques du graphe** (§3.17, demande R-R1 pour les tampons) ; les historiques temporels de l'image sont à `upscaling.md` |
| indice d'instance dense attribué par le rendu ; nuanceur qui interpole ; forme matrice exacte d'un enregistrement cisaillé ; seuil de bascule de l'interpolation | `frame.md` §3.9, §13 | §3.5 (table entité → place sur la carte ; le champ de l'enregistrement reste l'indice de l'entité, demande F-R1) ; §3.6 (réserve des mobiles, interpolation à τ de chaque vue) ; §3.6 (enregistrement linéaire de suite, demande F-R2) ; §3.4 (`LatePresented`, `CpuInterpolated`, `VANISHED`, publication complète) ; `bench/rendu-mobiles` mesure le seuil |
| enregistrements neutres au noyau commun, indice de pipeline compris ; choix mesh ou calcul plus indirect | `gpu.md` §3.15 | §3.13 |
| recettes et matières par manifeste, sommets lus par le shader, demandes `ForLoad`, matière neutre par famille et par passe, déclaration des trois variantes | `shaders-et-pipelines.md` §13.6 (brouillon) | §3.13, §10 ; `crates/t3dd_renderer/shaders/manifest.toml` |
| l'image d'une vue nommée par son indice de liaison et un point de la chronologie ; une image neuve de la vue demande une image de la sortie, sans salir l'interface ; `ViewOutputId` | `interface-de-jeu.md` §13.6 demande 14 | §3.20 |
| la vue 3D, cible du rendu à la taille du trou, composée sur la carte sans copie ; la grille passe au rendu du moteur | `editeur.md` §3.10, pas 10 | §3.18 (grille), §3.20 (vue) |
| la sélection par l'identifiant au pixel et par rectangle sur la carte (T-EDI-7) | `docs/regles/03` | §3.20 (`render.view.pick`, `render.view.pick_rect`) |
| mode de référence ; images d'historique déclarées ; mires `motion-reprojection`, `fine-detail-flicker`, `object-detail`, `scale-render` et leurs lots ; loin de l'origine dans le premier lot de mire d'image | `mires.md` §15 | §3.19 (mode de référence), §14 (lots `mires-rendu-*`) |
| scène GPU à identifiant stable et deltas à l'instance ; culling en deux passes sans lecture en retard ; description de vue commune ; tampon de visibilité 64 bits avec plan B ; classe de complexité par tuile ; place des cheveux, de l'eau, du verre et du brouillard local | `etude-matieres-eclairage.md` §4 | §3.5, §3.10, §3.8, §3.14 (écart dit au §13.1 sur la forme de stockage), §3.21 ; la classe par tuile est au classement de `eclairage.md` |
| interface de dessin à deux voies ; format de paquet figé tôt ; tampon de visibilité dès P3 ; traversée par niveaux ; champ « déformé après coup » ; mécanisme de transition de niveau ; vecteurs exacts | `etude-rendu.md` §4.3 | §3.13, §3.7, §3.14, §3.10, §3.7, §3.12, §3.15 |
| vitesse universelle, masques, indicateur de pré-exposition | `etude-image-temporelle.md` §R3 | §3.15 (vitesse, masques réservés) ; la pré-exposition à `eclairage.md` |
| compteur de version des ombres et interface de visibilité, réservés dès P3 | `etude-ombres.md` question 8, T-RND-29 | §3.21 (`SceneChangeLog`, vues d'ombre dans la table des vues) |
