# Textures virtuelles — 2. Exigences, réponses, existant, choix, nos risques (partie 1)

Index : [003-textures-virtuelles-sommaire-et-validation.md](003-textures-virtuelles-sommaire-et-validation.md)

## 2. Exigences reprises des specs

### 2.1 Exigences du sujet

| Exigence | Réponse | Section |
|---|---|---|
| `EX-1` un échantillon se comporte comme une texture ordinaire, avec repli garanti | `vt_sample` a la forme d'un échantillon ordinaire ; repli sur l'ancêtre résident par la table ou la carte de niveau ; racine résidente avant la publication | §3.8, §3.18 |
| `EX-2` aucune lecture de la carte ne bloque ; aucune attente d'E/S ou de transcodage dans une image | sondage de la clôture (010 §3.13) ; lectures par 017 en fond ; aucun transcodage sur le chemin normal (tuiles prêtes pour la carte) | §3.11, §3.12.1 |
| `EX-3` scène immobile : coût quasi nul ; définir « rien n'a changé » | six époques (dont « transformées et déformations ») ; écriture conditionnelle ; dispatch indirect à zéro groupe ; aucune lecture | §3.19 |
| `EX-4` aucune allocation dans le chemin d'image | tampons et listes réservés au départ, dimensionnés sur l'occupation ; essai d'allocation | §6 |
| `EX-5` capacités plafonnées : dégradation douce et saturation lisible | compteurs, événement `vt.feedback_saturated`, capacité qui grandit au point de service suivant, biais local en attendant | §3.10.5 |
| `EX-6` budgets selon la nature de la page et son coût, réglables à chaud | deux budgets en temps : disque (017) et carte (`vt.produce.gpu_budget_fraction`) ; coût par page mesuré par producteur | §3.11.3 |
| `EX-7` plus petit niveau résident, prioritaire, hors budget | racines dans la charge en ligne du paquet (017 §3.27) ; produites avant publication pour les textures produites | §3.18 |
| `EX-8` réserve écrite à un point défini ; table cohérente au moment de la lecture | passe « production » puis passe « table » avant la passe de matière, dans le graphe (012) | §3.11.4 |
| `EX-9` éviction cohérente avec le repli | clé (âge, niveau) ; un parent ne part pas avant ses enfants ; âge plus récent que `vt.evict.min_age_frames` jamais évincé | §3.14 |
| `EX-10` pression : dégradation progressive | biais par classe de priorité, par pas, avec garde sur les racines | §3.15 |
| `EX-11` invalidation : l'ancien contenu reste visible ; priorité | page neuve produite dans une page libre, puis bascule de l'entrée ; priorité d'invalidation | §3.16 |
| `EX-12` format de tuile lisible puis transférable sans recopie évitable | tuiles de 018 en ordre de tuiles éparses ; lecture droit dans la tuile (Metal IO, DirectStorage) quand l'étendue n'a pas de codec | §3.12.1 |
| `EX-13` tout accessible sans interface et par un même canal | commandes du §9 | §9 |
| `EX-14` disque et rendu par la même interface de producteur ; espaces, réserves, besoin, budgets partagés | trait `PageProducer` ; familles de §3.12 | §3.12 |

### 2.2 Questions du sujet

| Question | Réponse | Section |
|---|---|---|
| `Q-1` source du besoin ; retard acceptable | mixte : plancher par texture de 017, écriture conditionnelle par le shader, retour matériel en option ; retard visé : une image pour une page produite par la carte | §3.10 |
| `Q-2` état stable, reprise | six époques ; à la reprise, l'écriture reprend à l'image même où une époque bouge | §3.19 |
| `Q-3` table en texture ou éparse matérielle | les deux, sous une interface ; une grille de zones au-dessus | §3.3, §3.4 |
| `Q-4` plafonds | plus d'espaces : index du descripteur dans la table des ressources ; jusqu'à 2¹⁶ pages par axe et par zone ; zones sans limite pratique (indice sur 32 bits) ; couches par texture : `vt.layers.max` | §3.4, §3.7 |
| `Q-5` taille de tuile et de bordure figées à la cuisson ? | chemin éparse : tuile de l'API, sans bordure ; chemin à table : page et bordure de la recette (`cook.texture.vt_page_texels`, `cook.texture.vt_border_texels`), choisies par profil | §3.5 |
| `Q-6` budget disque contre rendu, en temps | deux budgets en part de la période d'image ; coût par page mesuré | §3.11.3 |
| `Q-7` analyse parallèle | le gros du travail est sur la carte ; le reste en tranches par clé, sans verrou | §3.11, §5 |
| `Q-8` un seul gestionnaire de résidence ? | oui : 017 ; ce design est un client | §3.14 |
| `Q-9` filtrer sans bruit | éparse : matériel ; table : trilinéaire exact aux niveaux hauts, stochastique avec réemploi aux niveaux bas | §3.8.2 |
| `Q-10` production pilotée par la carte, partagée | oui : composition en calcul, dessin indirect ; le sol de 030 et le lointain de 372 en sont des producteurs | §3.12.2, §3.12.3 |
| `Q-11` couleur de repli jamais visible | publication de la texture seulement quand sa racine est résidente | §3.18 |
| `Q-12` grain du suivi des zones sales | une version par page ; rectangles convertis en pages à chaque niveau produit | §3.16 |
| `Q-13` adaptative plus rapide, sans va-et-vient | croissance sous budget en temps, plusieurs zones par image ; remappage sur la carte ; deux seuils et un temps de maintien | §3.17 |
| `Q-14` Metal sans tampon persistant ni compression directe | file de mise à jour des correspondances (Metal 4) ou encodeur d'état ; page encodée dans un tampon, copiée dans la tuile par la file de copie | §3.9, §3.13 |

### 2.3 Demandes des autres designs

| Demande | Origine | Réponse | Section |
|---|---|---|---|
| `R-TV-17` le sol est un producteur de pages : une fonction de composition par page | 030 §3.26 | producteur « composition en calcul » ; contrat de 030 repris mot pour mot (page = niveau + tuile du monde ; canaux de 015) | §3.12.2 |
| « donner la fonction de résidence des textures virtuelles » | 015, partie 023 (demande faite à P4) | 017 la renvoie à P10 ; ce design la donne : `vt_sample` et ses variantes, appelées par `sample_material_texture` quand l'indice porte le bit « virtuelle » | §3.8 |
| entrée « demandes du GPU » du client | 017 §3.29, partie 014 (`ResidencyClient::gpu_requests`) | employée pour les pages du disque | §3.11.2 |
| section `vt_pages` réservée | 018 §3.43.1 | contenu défini : pages avec bordure pour les profils sans `[sparse]` | §3.12.1 |
| décalques cuits dans la texture virtuelle | 026 (effets) | producteur « dessin », emprise et options par primitive ; 030 compose déjà les décalques du sol | §3.12.3, §3.12.7 |
| lointain et carte réduite par le même producteur (T-IO-9) | 372 §3.11, §3.15 | 372 rend par le rendu hors ligne de 014 ; une carte réduite très grande peut se ranger dans une texture virtuelle adaptative | §3.17 |
| famille de mire `texture-detail` | 011 (mires), défauts `VTX-R1`, `VTX-R2`, `VTX-R6`, `VTX-R13b` | scène d'essai et compteurs fournis | §12 |

### 2.4 Décisions reprises

| Décision | Ce qu'elle impose | Section |
|---|---|---|
| DEC-167 | deux chemins dès P4 (017 a les mips entiers) ; brevets du texturage éparse et du retour lus avant de valider le besoin | §3.3 |
| DEC-334 | formats ouverts BC7, BC5, BC4, ASTC ; RDO ; textures virtuelles pour la mémoire résidente ; aucune compression neuronale. Si elle s'ouvrait un jour (« décodée au retour », DEC-167), elle serait un producteur « disque » de plus, sans refonte | §3.6, §3.12, §3.13 |
| DEC-336 | textures éparses dans le chargement dès P4 | §2.6 |
| DEC-342 | indice de matière sur 16 bits ; texture virtuelle du sol | §3.12.2 |
| DEC-101 | module au choix, rien quand il est éteint | §3.2 |
| DEC-148 | aucun trait de machine supposé ; tout se lit au démarrage | §3.9 |
| DEC-264 | aucune promesse de 030 retirée : « deux à trois lectures par pixel de sol » reste ; compte par chemin et par niveau, écart écrit et question Q-VT-6 | §3.8.5, §3.12.2 |
| DEC-313 | techniques connues vérifiées sur internet | — |

### 2.5 Fonctions attendues, une à une

Chaque fonction attendue a sa place ici. Aucune n'est retirée.

| Fonction attendue | Ici | Section |
|---|---|---|
| texture virtuelle lue du disque | producteur « disque » | §3.12.1 |
| texture virtuelle rendue à l'exécution | producteurs « calcul » et « dessin » | §3.12.2, §3.12.3 |
| bas niveaux cuits, niveaux fins rendus, redirection par niveau | redirection par niveau | §3.12.6 |
| texture virtuelle adaptative | grille de zones | §3.17 |
| préchargement d'une zone à un niveau | `vt.prefetch` | §9 |
| demande de tuiles pour une taille d'écran (interface) | `vt.request_for_screen` | §9 |
| invalidation de zone avec priorité | `vt.invalidate` | §3.16 |
| mise à jour continue | remplacée par les versions ; le réglage d'un producteur « animé » demande une page par période déclarée | §3.16 |
| biais de mip selon la résidence | biais par classe | §3.15 |
| couleur de repli | gardée, jamais visible en usage normal | §3.18 |
| lightmaps virtuelles | aucune carte de lumière en P3 ; producteur prévu | §3.12 |
| peinture de maillage virtuelle | couche écrite | §3.12.5 |
| enregistrement et rejeu des demandes | traces | §3.11.5 |
| statistiques, vidages, surimpressions | commandes et vues | §9 |
| vider le cache, vider le cache du disque, recréer les réserves | `vt.flush`, `vt.flush --cold`, `vt.pool.rebuild` | §9 |
| capture d'image du rendu des pages | marqueurs et capture de la carte (010 §3.21) ; `vt.capture_next_production` | §9 |
| textures plus grandes que le côté maximal | grille de zones | §3.4 |
| textures UDIM (groupe de fichiers en un asset, tuiles de tailles différentes) | une tuile UDIM = une zone ; import en groupe demandé à 018 (`R-VT-9`) | §3.4.1 |
| volume placé dans le niveau, calé sur une entité source (« set bounds ») | emprise, `vt.footprint.fit` | §3.12.7 |
| sortie de matière vers la texture, nœud de remplacement, nœuds du niveau écrit | nœuds de 015 (`R-VT-8`) | §3.12.7 |
| nœud de lecture de la texture produite (position du monde) | « lire la texture virtuelle », `vt_sample_footprint` | §3.12.7 |
| options d'un composant : textures où il écrit, dessin dans la passe principale, niveaux grossiers sautés, couverture minimale, ordre de tri | options par primitive, `vt.primitive.set` | §3.12.7 |
| écrivains attendus immobiles | écrivains mobiles permis, pages vues refaites seulement | §3.12.7 |
| type de matériau et formats par plateforme | profil de 018 ; `vt.produce.formats` lu | §3.6 |

### 2.6 Ce qui existe déjà et que ce design réutilise

| Existant | Où | Ce que ce design en fait |
|---|---|---|
| gestionnaire de résidence, budgets en temps, classes de lecture, priorité par taille projetée | 017 §3.25 à §3.28 | client ; pages du disque comme unités |
| chemin éparse des textures **ordinaires** (mips entiers liés en tuiles) | 017 §3.29, crate `t3dd_streaming` (DEC-336) | même liaison de tuiles, à la tuile près au lieu du mip entier (demande `R-VT-1`) |
| tuiles de 64 Kio en ordre éparse, étendues de 1 à 4 tuiles, queue de mips en ligne | 018 §3.43.1 | format des pages du disque, chemin éparse |
| section `vt_pages`, réglage `cook.texture.virtual` | 018 §3.43.1, partie 015 | pages avec bordure du chemin à table |
| capacités `[sparse]`, `[sampler_feedback]`, file de copie, lecture directe d'un fichier vers la carte | 010 §3.17, table des chemins | lues au démarrage |
| table des ressources sans liaison, tas placés | 010 §3.8 | descripteurs, réserves |
| graphe de rendu, accès déclarés | 012 | passes de ce design |
| tampon de visibilité, passe de matière en calcul, dérivées exactes | 014 | lieu de l'écriture du besoin |
| `sample_material_texture`, quatre échantillonneurs, `material.texture.anisotropy` | 015 §3.19 | appelle `vt_sample` |
| `mip_bias_scale` des constantes de vue | 032 (R-U4) | entre dans le niveau voulu |
| somme de préfixe, tri par base, compaction | 333 | compaction des demandes, sélection des pages à évincer |
| groupe `textures` des niveaux de rendu | 369 §3.4 | groupe des réglages `vt.*` |

### 2.7 Qui possède quoi

| Chose | Propriétaire | Ce design |
|---|---|---|
| lecture d'un bloc, décodage zstd, budget `Gpu` | 017 | demande et applique |
| cuisson d'une recette virtuelle | 018 | dit le contenu des pages |
| composition d'une page de sol | 030 | appelle |
| canaux, formats, échantillonneurs | 015 | lit |
| registre des textures virtuelles, zones, réserves, table, carte de niveau, besoin, production, éviction | **ce design** | possède |
| encodeur des pages en calcul | **ce design** | possède |
| outil de peinture de l'éditeur | P8 | fournit la couche écrite |

### 2.8 Choix par choix

| Sujet | Nous faisons | Gain | Banc |
|---|---|---|---|
| Textures éparses | éparse là où l'API l'offre ; table ailleurs | −12,9 % de texels, une lecture de moins, anisotropie entière | `prep-eparse-contre-table` |
| Écriture du besoin | écriture seulement quand le niveau voulu manque, dédoublonnée par vague | zéro écriture au repos | `prep-retroaction` |
| Compaction | dispatch indirect, à zéro groupe si rien n'est demandé | aucune passe au repos | `vt_idle_costs_nothing` |
| Analyse de la demande | traitement sur la carte ; âge sur la carte ; reste en tranches | moins de processeur, aucun verrou | `prep-vt-production` |
| Délai d'une page | demande traitée sur la carte à l'image suivante | −2 images au moins | `prep-vt-reaction` |
| Budget | budget en temps mesuré | remplissage plus rapide quand l'image est légère | `prep-vt-production` |
| Espaces et pages | aucun espace ; 2¹⁶ pages par axe par zone ; zones | aucune texture muette | `vt_no_space_limit` |
| Biais | biais par classe de priorité | une texture ne floute pas une autre | `vt_bias_is_per_class` |
| Versions des pages | versions par page | aucun travail sans besoin | `vt_unchanged_page_not_reproduced` |
| Éditeur | même chemin qu'en jeu | aucune cassure de rythme | `vt_never_blocks_a_frame` |
| Changement d'un réglage | blocs de réserve ajoutés ou rendus | aucun accroc | `vt_pool_resize_recreates_nothing` |
| Allocation adaptative | plusieurs zones sous budget en temps, remappage sur la carte | croissance plus rapide | `prep-vt-adaptative` |
| Copie sur Metal | file de copie ou lecture directe dans la tuile ; encodage dans un tampon puis copie | aucune attente | `prep-vt-production` |

### 2.9 Nos risques

| Risque | Notre réponse | Vérification |
|---|---|---|
| `VTX-R1` chaîne rejouée à chaque image | écriture conditionnelle, époques, dispatch indirect, âge sur la carte (§3.10, §3.19) | `vt_idle_costs_nothing` ; C-5 |
| `VTX-R2` balayage de la réserve | compteurs tenus à chaque allocation et éviction ; aucun parcours (§3.15) | `vt_no_pool_scan` |
| `VTX-R3` mise à jour continue au hasard | versions par page ; producteur « animé » à période déclarée (§3.16) | `vt_unchanged_page_not_reproduced` |
| `VTX-R4` grosses structures refaites à chaque image | tout réservé au départ, gardé d'une image à l'autre (§6) | C-2 : `vt_service_allocates_nothing` |
| `VTX-R5` attentes sur le fil de rendu | aucune ; capture hors temps réel par `vt.settle`, hors de l'image (§3.11.6) | `vt_never_blocks_a_frame` |
| `VTX-R6` latence et pages floues | traitement sur la carte ; prédiction de 017 ; préchargement de niveaux intermédiaires (§3.10, §3.11) | `prep-vt-reaction` |
| `VTX-R7` budgets en pages | budgets en temps mesuré (§3.11.3) | `prep-vt-production` |
| `VTX-R8` pertes silencieuses | compteurs, événements, capacité qui grandit (§3.10.5) | `vt_feedback_overflow_is_reported` |
| `VTX-R9` verrou global, mono-écrivain | tranches par clé ; état publié sans verrou (§5) | `prep-vt-production` (C-4) |
| `VTX-R10` table non mise à jour après réallocation | une texture n'est publiée qu'avec sa table et sa racine prêtes (§3.18) | `vt_new_texture_never_samples_garbage` |
| `VTX-R11` variantes d'échantillonnage | une fonction, branche uniforme, aucun axe de recette (§3.8) | `vt_sampling_adds_no_variant` |
| `VTX-R12` adaptative lente, va-et-vient | budget en temps, remappage sur la carte, deux seuils et maintien (§3.17) | `prep-vt-adaptative` |
| `VTX-R12b` reconstruction au changement de réglage | blocs de réserve ; recuisson incrémentale (§3.6) | `vt_pool_resize_recreates_nothing` |
| `VTX-R13` Metal sans tampon persistant ; verrou de clôture qui bloque tout | lecture droit dans la tuile, anneau d'envoi de 017, sondage de clôture seul (§3.9) | revue ; `vt_never_blocks_a_frame` |
| `VTX-R13b` bruit de choix de niveau | filtrage par niveau de rendu (§3.8.2) | `prep-vt-filtrage` |
| `VTX-R14` bordures et tuiles figées | éparse sans bordure ; bordure réglable par profil au chemin à table (§3.5) | `prep-eparse-contre-table` |
