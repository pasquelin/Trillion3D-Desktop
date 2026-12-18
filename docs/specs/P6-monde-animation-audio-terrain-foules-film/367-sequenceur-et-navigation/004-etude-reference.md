# Spec — Séquenceur, rendu de film et navigation

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-18 |
| **Modules de l'app de référence parcourus** | MovieScene, MovieSceneTracks, LevelSequence, CinematicCamera, MovieRenderPipeline (cœur, passes, réglages, encodeur MP4), CinematicPrestreaming (survol), NavigationSystem, AIModule (suivi de chemin, foule), MassNavigation (évitement), MassCrowd et ZoneGraph (existence seulement) |
| **Design associé** | à écrire : designs du séquenceur et du rendu de film (brief P6 « séquenceur et film »), design de la navigation (brief P6 « PNJ, navigation et foules ») ; aucun sommaire n'existe encore |

## 1. Périmètre

Cette spec lit trois choses : (A) la lecture d'une séquence dans le temps (horloge, pas, boucle, événements, caméra, réseau, son) ; (B) le rendu d'une séquence en images (Movie Render Queue et sa génération par graphe) ; (C) la navigation : maillage de navigation, requêtes de chemin, suivi de chemin, foule.

Ce qu'elle ne répète pas :

| Sujet | Où il est lu |
|-------|--------------|
| Modèle du document (liaisons, pistes, sections, canaux), mélange, éditeur de courbes, outils d'édition, enregistrement, montage de plans, résumé du rendu | `../019-animation/001-etude-reference.md` §17 et §18 |
| Mixage, voix, propagation du son | `../020-audio/001-etude-reference.md` |
| Requêtes de collision, contrôleur de personnage | `docs/specs/P5-physique/027-physique/001-etude-reference.md` |
| Décision, perception, langage des PNJ | brief P6 « PNJ, navigation et foules » (hors lecture ici) |

Tension de rangement. Le nom du dossier réunit séquenceur et navigation ; le brief place la navigation dans un chantier à part. Cette spec la lit quand même. Le design peut la scinder (Q-1).

L'étude de Trillion3D du même dossier (`001-…` à `003-…`) dit ce que le web sait faire. Elle n'est pas un modèle (DEC-057).

## 2. Rôle du système

Séquenceur (A) :

1. **avance** le temps d'un document de pistes, par l'horloge du monde ou une horloge extérieure ;
2. **écrit** des valeurs dans des objets vivants et **mémorise** leur valeur d'avant ;
3. **déclenche** des événements dans le code du jeu, dans le sens du temps ;
4. **choisit** la caméra de la vue et **mélange** deux caméras ;
5. **compose** des sous-séquences (décalage, échelle, priorité) ;
6. **se synchronise** avec un serveur et avec un son.

Film (B) :

7. **avance** le monde de jeu à pas fixe, **évalue** la séquence, **rend** plusieurs sous-images par image de sortie, les **accumule** et les **écrit** ;
8. **tient** une file de travaux, un état de travail par plan, et un nommage par jetons.

Navigation (C) :

9. **construit** un maillage de marche par tuiles, depuis la collision des objets ;
10. **répond** aux requêtes de chemin, avec des coûts par zone ;
11. **conduit** un agent le long d'un chemin ;
12. **évite** les voisins, par une foule sur maillage ou par un système à entités.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Sequencer | séquenceur : document de pistes, lecteur, éditeur | trois parties liées |
| séquence de niveau | document de séquence qui agit sur le monde | d'autres types : séquence d'acteur, séquence modèle |
| lecteur de séquence | acteur ou objet qui joue une séquence | porte les réglages de lecture (section 5) |
| résolution de tick | pas de temps entiers par seconde | 24 000 par défaut |
| cadence d'affichage | images par seconde montrées | 30 par défaut |
| biais hiérarchique | priorité entre séquence mère et sous-séquence | entier de 16 bits (CL-6) |
| état avant animation, mode de fin | valeur d'avant ; garder ou restaurer à la sortie d'une section | rendu à l'arrêt selon le mode |
| coupure de caméra | piste qui désigne la caméra de la vue | passe par le contrôleur du joueur |
| Movie Render Queue, Movie Render Graph | rendu de film par configurations, puis par graphe de nœuds | greffon éteint par défaut (019 §17.8) |
| réchauffe | images jouées avant la première image écrite | « de moteur » (sans rendu) ou « de rendu » (rendue, jetée) |
| sous-échantillon temporel | une sous-image dans l'intervalle d'obturateur | un pas du monde chacune |
| Recast, Detour | construction du maillage ; requêtes et foule | bibliothèques d'origine, adaptées |
| maillage de navigation, zone, lien | polygones de marche par tuiles ; catégorie avec coût (64 au plus) ; arête hors maillage | « smart link » quand le lien a un état |
| invocateur de navigation | objet autour duquel on génère le maillage | rayons 3 000 et 5 000 cm (code) |
| Mass, Zone Graph | cadre à entités dont l'évitement agit par forces ; graphe de voies | lus en survol |

## 4. Flux de bout en bout

### 4.1 Une cinématique jouée dans le jeu (A)

1. Le code ou un acteur lecteur demande la lecture. Le lecteur peut attendre une horloge extérieure prête avant de partir.
2. À chaque image, le monde diffuse le signal des séquences **avant** les ticks d'acteurs. Le gestionnaire groupe les lecteurs par intervalle de tick, arrondi à 50 ms par défaut (code). Un groupe dont l'intervalle n'est pas écoulé saute l'image.
3. Chaque lecteur calcule son pas : durée de l'image du monde, fois la vitesse (signe inversé en arrière), fois la dilatation du temps du monde. La pause du monde coupe le lecteur, sauf s'il demande de continuer en pause.
4. Il calcule la nouvelle position (nombre entier de ticks plus une fraction). À la borne de fin : il joue d'abord les images restantes de la boucle en cours, puis repart du début avec le reliquat de temps (un saut, marqué « bouclé »). Sans boucle ou boucles épuisées, il clampe la position et finit. Le nombre de boucles est un entier : 0 = aucune, −1 = sans fin.
5. Il met en file une demande d'évaluation : plage de temps, sens, drapeau de saut. Rien n'est écrit dans le monde à ce stade.
6. Le gestionnaire purge chaque groupe, dans cet ordre : recompilation si le document a changé ; import (les entités de la plage courante sont ajoutées ou retirées) ; apparition des objets ; instanciation ; **évaluation** (la seule phase répartie sur des fils, au-delà de seuils d'entités) ; finalisation ; **déclenchement des événements** ; post-évaluation. Un budget de microsecondes par groupe peut couper la purge ; le reste passe à l'image suivante (budget nul par défaut, code).
7. Les événements d'une plage sont triés par instant (décroissant en arrière), puis appelés un par un sur le fil de jeu, par réflexion, dans le code de la scène. La position de déclenchement par défaut est « fin de l'évaluation ». Les événements peuvent être supprimés jusqu'à un instant donné.
8. Les actions différées (pause, arrêt) tournent à la fin. Les acteurs tickent ensuite et lisent les valeurs écrites.

Chemin « rien ne change ». Une séquence en pause ne calcule aucun pas. Une séquence arrêtée n'a plus d'entité. Un groupe sans lecteur disparaît. Une durée nulle n'est pas évaluée et n'avertit qu'une fois.

Chemin d'arrêt. Au mode de fin « restaurer », l'arrêt rend chaque valeur mémorisée, détruit les objets à apparition et rend la vue du joueur à sa cible d'avant.

### 4.2 Une image de film (B)

1. Le travail est lancé dans le processus de l'éditeur ou dans un processus neuf (mode de jeu, sans éditeur). Une surcharge de jeu force environ 35 réglages de console (qualité maximale) ; ils sont restaurés à la fin.
2. Le moteur reçoit un pas de temps imposé. La séquence est jouée avec une horloge imposée. Le plan est « sauté » à son début, puis joué en avant.
3. États du plan : **réchauffe** (images de moteur, puis jusqu'à 32 images de rendu jetées par défaut), **flou** (une image évaluée au-delà de la première pour avoir des vecteurs de vitesse), **rendu**, **refroidissement** (rendu non écrit, pour les débruiteurs temporels).
4. Pour chaque image de sortie, chaque sous-échantillon temporel est **un pas du monde complet** : animation, physique, particules, tissu avancent. Chaque pas rend un nombre d'échantillons spatiaux (avec décalage de pixel). L'indice d'image du moteur est forcé pour aider la détermination du lissage temporel.
5. Les images lues sur la carte graphique sont **accumulées côté processeur** dans des plans en mémoire (avec recouvrement si l'image est en tuiles). La moyenne est écrite par un fil de sortie.
6. Les images s'écrivent dans l'ordre ; une écriture échouée arrête le travail. L'audio est rendu en parallèle, en mode déterministe (argument de lancement exigé). Le travail passe ensuite par la finalisation puis l'export.

Chemin d'erreur. Je n'ai trouvé ni reprise d'un plan à moitié rendu, ni saut des images déjà écrites [à vérifier].

### 4.3 Un PNJ va d'un point à un autre (C)

1. Le contrôleur d'IA demande un déplacement : but (point ou acteur), rayon d'acceptation, filtre, chemin partiel permis ou non [à vérifier].
2. Le système de navigation choisit le maillage de l'agent, par rayon et hauteur. Il lance la requête : A* sur les polygones, coûts par zone, au plus 2 048 nœuds par défaut (code). La requête est synchrone sur le fil appelant, ou mise en file (flux 4.4).
3. Le composant de suivi reçoit le chemin. À chaque image il vise le point suivant et demande le mouvement. Il teste l'arrivée (rayon de l'agent et du but compris). Il détecte le blocage avec un seuil de 10 cm, 10 échantillons et un intervalle de 0,5 s (code ; règle exacte à vérifier). Si le chemin est invalidé par une tuile refaite, il se replanifie [à vérifier].
4. Variante foule : l'agent s'inscrit auprès du gestionnaire. Chaque image, le gestionnaire exécute en série sept étapes : correction du couloir de chemin, replanification, voisinage, point suivant, direction, évitement, retour des vitesses (plus la résolution des collisions, si elle est active).

### 4.4 La génération du maillage (C)

1. Les objets « pertinents » sont dans un arbre spatial. Un changement marque une zone « sale ». À 60 Hz (code), les zones sales deviennent des tuiles à refaire.
2. Par défaut la collecte de la géométrie se fait **sur le fil de jeu**, par tranches de temps.
3. Chaque tuile est revoxélisée entièrement par une tâche de fond (watershed pour les régions). Les tâches sont limitées à deux fois le nombre de fils.
4. Le fil de jeu applique la tuile finie. Une fonction permet d'interrompre les requêtes en file : elles s'arrêtent entre deux requêtes et le fil de jeu attend la tâche. Je n'ai pas trouvé son appelant dans le module [à vérifier].
5. Mode par défaut : **statique** (configuration livrée). Le maillage cuit à l'éditeur ne change plus à l'exécution. Les modes « modificateurs seuls » et « dynamique » sont à choisir.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | réglages de lecture (valeurs du code) : démarrage auto faux, boucles 0, vitesse 1, début 0, début aléatoire faux, coupure des entrées de déplacement et de visée faux, cacher joueur et interface faux, couper les coupures de caméra faux, pause à la fin faux, forçage du mode de fin aucun, intervalle hérité vrai, poids dynamiques faux | éditeur, code | au lancement | |
| entrée | temps (saut, jouer jusqu'à) ; horloge extérieure (plateforme, audio, timecode, personnalisée) | code, périphériques | à la demande ; par image | défaut : tick du monde |
| sortie | valeurs écrites dans des propriétés | objets du monde | par image jouée | réflexion, chemin rapide par décalage mémoire, ou fonction de repli |
| sortie | événements ; vue (cible de caméra du premier joueur local) | code de la scène ; contrôleur | par plage ; par coupure | fil de jeu seulement |
| sortie | pose d'une séquence sans la jouer (interrogation) | outils | à la demande | non lue [à vérifier] |
| entrée | configuration de travail de film | éditeur, ligne de commande, script | par travail | |
| sortie | images (PNG, JPEG, BMP, EXR multicouche), WAV, MP4 (Windows), encodeur externe, exporteur de montage | disque | par image | liste des fichiers par plan |
| entrée | objets pertinents, modificateurs, volumes, liens, invocateurs ; requête de chemin (départ, but, filtre, agent, mode) | monde ; IA | par changement ; par demande | synchrone ou en file |
| sortie | chemin : points, drapeaux de zone et de lien ; maillage cuit par morceaux | suivi de chemin ; chargement | par demande | |

## 6. Modèle d'exécution

**Séquenceur.** Le signal de tick des séquences arrive au début de l'image du monde, avant les acteurs. Les phases d'import, d'apparition, d'instanciation, de finalisation, d'événements et de post-évaluation tournent sur le fil de jeu. La phase d'évaluation passe en tâches quand le nombre d'entités ou la fragmentation dépasse des seuils (256 entités, fragmentation 32 ; code). Les événements sont appelés sur le fil de jeu. Les lecteurs de même groupe partagent un seul passage. Une pause ou un arrêt demandés pendant la purge sont différés.

**Film.** Tout tourne dans le monde de jeu au rythme de ticks imposés : une image du moteur par pas. Le fil de jeu avance, évalue, prépare la vue. La carte graphique rend. Une lecture asynchrone ramène l'image ; l'accumulation et l'écriture se font hors du fil de jeu [à vérifier : répartition]. Un rendu en tuiles refait le calcul de chaque tuile à chaque sous-pas.

**Navigation.** La requête synchrone s'exécute sur le fil qui l'appelle. Les requêtes en file sont groupées en **une seule tâche** de fond, qui les traite l'une après l'autre. Les résultats reviennent par rappel sur le fil de jeu. La génération des tuiles est en tâches de fond ; la collecte de la géométrie et l'application des tuiles sont sur le fil de jeu. La foule Detour tourne **tout entière sur le fil de jeu**, en série, une étape après l'autre. Les processeurs de Mass travaillent par blocs d'entités, groupés et ordonnés (évitement après le niveau de détail).

## 7. Mémoire

- **Clé de courbe.** Le temps est un entier de 32 bits dans un tableau ; la valeur est dans un tableau parallèle. Une clé de flottant garde valeur, tangente (quatre flottants et un octet) et deux modes : environ 26 octets d'après le commentaire du code, plus 4 pour le temps. Une table de poignées de clés accompagne le canal [à vérifier : présente hors éditeur].
- **Entités d'évaluation.** Un champ d'évaluation par séquence, découpé par plages de temps ; les entités d'une plage sont créées au passage et retirées après (étapes « chères » d'après les commentaires).
- **Données compilées.** Cuites avec la séquence. Dans l'éditeur, une signature change à chaque modification et fait recompiler [à vérifier : coût].
- **État avant animation.** Une valeur par propriété modifiée, en mémoire seulement, jusqu'à l'arrêt.
- **Film.** Des plans d'accumulation par canal et par passe dans la mémoire du processeur (type de donnée à vérifier), plus l'historique temporel alloué par tuile (vrai par défaut ; repli en mémoire système : faux). Les coûts s'ajoutent par passe et par caméra supplémentaire.
- **Navigation.** Un pool de 1 024 tuiles, 3 couches par tuile attendues (12 au plus), polygones désignés par un identifiant de 64 bits partagé entre tuile, polygone et sel. Au plus 2^20 tuiles. 64 zones. La mémoire par tuile n'est pas lue.

## 8. Invariants

- **INV-1.** Le temps du document est un entier de ticks ; l'évaluation peut tomber entre deux images (sous-trame en flottant de 32 bits).
- **INV-2.** Le signal de séquence passe avant les ticks d'acteurs, dans la même image.
- **INV-3.** Les événements d'une plage sortent triés par instant, croissant en avant, décroissant en arrière.
- **INV-4.** Une séquence ne s'évalue qu'à partir d'une demande en file ; la purge a des phases dans un ordre fixe.
- **INV-5.** Une valeur écrite est la dernière évaluée ; à l'arrêt, le mode de fin décide si l'état d'avant revient.
- **INV-6.** Le film n'écrit une image qu'après la réchauffe, et dans l'ordre des images.
- **INV-7.** Un polygone de navigation se désigne par un identifiant de 64 bits ; le nombre de zones est de 64 au plus.
- **INV-8.** Le nombre d'agents d'une foule Detour est borné par un réglage lu à la création du gestionnaire [à vérifier : allocation].

## 9. Cas limites et pièges

- **CL-1. Cadence de télévision non entière.** À 24 000 ticks par seconde et 29,97 images par seconde, une image vaut 800,8 ticks. À 59,94 : 400,4. À 23,976 : 1 001 (exact). Que fait l'éditeur de l'arrondi ? [à vérifier]. Piège : une clé « à l'image 100 » ne tombe pas sur un tick entier.
- **CL-2. Durée maximale.** Le numéro d'image est un entier signé de 32 bits : 2^31 / 24 000 ≈ 89 478 s, soit 24,8 h. La sous-trame est un flottant de 32 bits, sans règle d'arrondi lue. Piège : un temps de studio très long dépasse la plage.
- **CL-3. Texte d'aide inversé.** Le réglage qui choisit « verrouillé sur l'affichage » a un texte d'aide qui dit l'inverse du code. Le code gagne : par défaut, **sous-trame** (non verrouillé).
- **CL-4. Boucle.** À la borne, la lecture finit les images restantes de la boucle avant de repartir. Les événements de ces images sortent. Piège : un grand pas peut sauter plusieurs boucles entières en une image ; leurs événements ne sortent pas, et le compte de boucles les ajoute.
- **CL-5. Événements de même instant.** Le tri lu n'est pas stable. L'ordre entre deux événements d'un même instant n'est pas garanti [à vérifier].
- **CL-6. Biais.** Dans un groupe de propriété, une entité de biais plus bas que le plus haut est ignorée, sauf drapeau de mélange. Le biais de la sous-séquence s'ajoute à celui de sa mère.
- **CL-7. Profondeur et cycles.** Je n'ai lu aucune limite de profondeur des sous-séquences. Un cycle est refusé seulement quand on change la cible dans l'éditeur [à vérifier : au chargement et à l'exécution].
- **CL-8. Fondu de caméra.** Les formes de fondu polynomiales (carré, cube, puissances 4 et 5) ont un équivalent de mélange de vue. Sinus, cercle, exponentielle et personnalisée tombent en **linéaire**, sans message.
- **CL-9. Plusieurs joueurs locaux.** La coupure agit sur le premier joueur local. La clé de l'état mémorisé est unique ; un commentaire du code prévoit l'écran partagé plus tard.
- **CL-10. Son sous dilatation.** La correction de désynchronisation du son (seuil 0,5 s) est ignorée sous dilatation du temps du monde (défaut). La dérive peut alors dépasser le seuil.
- **CL-11. Réseau.** Un client se recale de force au-delà de 200 ms d'écart avec le serveur. Il lisse la position par 50 échantillons sur 5 s au plus, et rejette ceux qui dévient de plus de 200 ms.
- **CL-12. Film : pas de retour en arrière.** Le moteur ne sait pas avancer en delta négatif. Le flou de la première image s'obtient en évaluant **au-delà** puis en revenant par un saut. Piège : la réchauffe et le saut dépendent de l'historique du monde.
- **CL-13. Film : tuiles.** Les tuiles ne gèrent pas le bloom ni certains effets d'écran. Le lissage temporel y est coupé de force. Le flou de référence du tracé de chemin est refusé avec les tuiles.
- **CL-14. Navigation : valeurs du code et de la configuration.** Le code dit 25 cm pour la cellule, la configuration livrée 19 cm (38 pour la résolution la plus basse) : la configuration gagne. Même cas pour l'agent (34 cm de rayon, 144 de hauteur), la pente (44°), la marche (35), la tuile (1 000 cm), la génération (statique).
- **CL-15. Chemin trop long.** La recherche s'arrête à 2 048 nœuds par défaut. Que rend-elle ? chemin partiel ou échec : [à vérifier].

## 10. Coûts observés

Constats de lecture. Aucune mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| purge du séquenceur : import, apparition, instanciation | travail sur le fil de jeu | à chaque borne de section franchie | nombre de sections qui commencent ou finissent |
| évaluation des canaux | travail réparti si seuils atteints | chaque image jouée | entités actives |
| recompilation du document | travail inutile (éditeur) | à chaque modification | taille de la hiérarchie |
| rendu d'une image de film | un pas du monde par sous-échantillon | à chaque image | échantillons temporels × spatiaux × tuiles² × passes × caméras |
| réchauffe | travail jeté | par plan | images de réchauffe (32 par défaut) |
| accumulation | lecture carte graphique, travail processeur | par échantillon | résolution × passes |
| génération de tuile | tâche de fond ; collecte sur fil de jeu | à chaque tuile sale | tuiles touchées, triangles de collision |
| application de tuile | fil de jeu ; attente possible des requêtes en file [à vérifier] | à chaque tuile finie | tuiles par seconde |
| requête de chemin | A* | par requête | nœuds visités (≤ 2 048) |
| requêtes en file | une tâche, séquentielle | chaque image avec des requêtes | nombre de requêtes |
| foule Detour | série sur fil de jeu, 7 étapes (8 avec collisions) | chaque image | agents (≤ 50), voisins (6), murs (8), échantillons (11 à 66) |
| évitement Mass | blocs d'entités, grille de hachage | chaque pas | entités × voisins |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `SEQ-F1` | Le film avance le moteur de jeu, il n'évalue pas un instant | chaque sous-échantillon est un pas complet du monde, en delta positif seulement ; réchauffe obligatoire (32 images rendues, jetées) ; saut puis lecture au début du plan | un plan rendu dépend de l'historique ; l'image N ne se refait pas seule ; l'accumulation temporelle coûte autant de pas de monde que d'échantillons ; pas de reprise lue | hors liste | haute |
| `SEQ-F2` | Le film est le rendu du jeu, avec des réglages forcés | environ 35 réglages de console mis au maximum, puis restaurés ; lissage temporel forcé hors tuiles ; tuiles sans bloom ni effets d'écran | qualité obtenue par contournement ; résultats sensibles à la version ; aucune garantie de reproductibilité (échantillon non transmis au tracé de chemin, note du code) | hors liste | haute |
| `SEQ-F3` | Le temps ne représente pas exactement les cadences de télévision, et il est borné | 24 000 ticks par seconde ; numéro d'image entier de 32 bits ; sous-trame flottante de 32 bits | 29,97 et 59,94 tombent entre deux ticks ; limite de 24,8 h ; arrondis à régler à chaque conversion | hors liste | haute |
| `SEQ-F4` | Seule la phase d'évaluation est répartie sur des fils | import, apparition, instanciation, finalisation, événements, post-évaluation tournent sur le fil de jeu ; l'évaluation passe en tâches seulement au-delà de seuils | une séquence qui franchit beaucoup de bornes à l'image coûte sur le fil de jeu ; un budget existe mais vaut 0 par défaut | D2 | moyenne |
| `SEQ-F5` | La mise à jour de la séquence précède et contraint les acteurs | le signal passe avant les acteurs ; une pause ou un arrêt demandés pendant la purge sont différés | l'état d'une image dépend de l'ordre ; des écritures tardives (script, rig) écrasent la séquence | hors liste | moyenne |
| `SEQ-F6` | Les événements dépendent du fil de jeu et d'un tri non stable | appel par réflexion, tri non stable | latence ; ordre incertain à instant égal | hors liste | moyenne |
| `SEQ-F7` | La vue appartient à un joueur local unique | une clé de sauvegarde ; mélange par le contrôleur | pas de plusieurs vues locales ; formes de fondu perdues sans message | hors liste | moyenne |
| `SEQ-F8` | Le son se corrige par rattrapage tardif | seuil de 0,5 s, ignoré sous dilatation du temps | dérive possible avant correction ; saut possible à la correction | hors liste | moyenne |
| `SEQ-F9` | Le rendu de film n'existe que sur ordinateurs de bureau, et l'encodage vidéo intégré que sur Windows | liste de plateformes Mac, Windows, Linux ; encodeur MP4 propre à Windows, erreur ailleurs | pas de film sur console ni sur mobile ; sorties vidéo par programme externe hors Windows | hors liste | moyenne |
| `NAV-F1` | Le maillage de navigation est statique par défaut, et le refaire coûte une tuile entière | mode statique livré ; revoxélisation complète de la tuile ; collecte de la géométrie sur le fil de jeu ; zones sales à 60 Hz | un monde qui change reste faux, ou coûte cher ; la documentation interne conseille de verrouiller la génération | D2 | haute |
| `NAV-F2` | La foule Detour est petite, en série, sur le fil de jeu | 50 agents alloués à la création ; sept étapes en série (huit avec les collisions) ; évitement par échantillons de vitesse (11 à 66) ; maillage unique | peu d'agents ; coût linéaire sur le fil de jeu ; hors maillage, pas d'évitement | D2 | haute |
| `NAV-F3` | Les requêtes en file forment une seule tâche séquentielle ; le fil de jeu peut l'attendre | une tâche groupe toutes les requêtes ; une fonction d'attente bloquante avec interruption existe (appelant non trouvé) | pas de parallélisme entre requêtes ; attente possible sur le fil de jeu | D2 | haute |
| `NAV-F4` | Les valeurs viennent de deux sources qui se contredisent | code et configuration livrée (cellule 25 contre 19, etc.) ; valeurs forcées avec avertissement | le résultat dépend de la configuration lue ; tout n'est pas réglable sans reconstruire | hors liste | moyenne |
| `NAV-F5` | La recherche hiérarchique est facultative et se confond avec la recherche plate | option de compilation pour les grappes de liens ; le constructeur affecte la même fonction aux deux modes | pas de recherche à longue distance par niveaux dans le cas par défaut [à vérifier : option active ou non] | D12 | moyenne |
| `NAV-F6` | Le maillage partitionné par monde est expérimental | l'option vaut faux par défaut ; zone de génération par grille | monde ouvert construit à la main ou par invocateurs | D12 | moyenne |

## 12. Comportements discutables à ne pas reproduire

- Mettre à jour les séquences avant les acteurs sans point d'écriture déclaré : historique d'un ordre de boucle.
- Rendre un film en rejouant le jeu (réchauffe, saut, pas de delta négatif) et cuire la qualité par réglages de console : le rendu d'image est lié au tick du moteur.
- Un fondu de caméra qui perd des formes sans le dire ; un mode de fin « défaut du projet » qui dépend d'un réglage non livré [à vérifier].
- Trois générations d'outils de rendu (capture ancienne, file à liste de réglages, file à graphe).
- Un maillage de navigation statique par défaut, refait par tuile entière ; des valeurs écrites dans le code et dans la configuration, avec forçage à l'exécution ; une foule dont la capacité est fixée à la création.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

Séquenceur :
- **État avant animation et mode de fin par section** : le monde revient tel qu'il était, par propriété, au choix de la personne.
- **Évaluation par entités, courbes en cache** : un segment d'interpolation par plage de temps, lu en temps constant dans le cas courant ; sept formes de segment.
- **Regroupement par intervalle de tick et budget** : les séquences secondaires tickent moins souvent ; la purge accepte un budget.
- **Sens du temps** : événements dans les deux sens, instant ouvert ou fermé, sauts, masque jusqu'à un instant.
- **Sous-séquences** avec décalage, échelle, déformation du temps et biais.
- **Réseau** : autorité du serveur, recalage au-delà d'un seuil, lissage sur fenêtre.
- **Préchargement des cinématiques** : des demandes de streaming enregistrées sont rejouées à l'avance.
- **Caméra de cinéma** : capteur, focale, ouverture, lames du diaphragme ; valeurs livrées en configuration.

Film :
- Travail par plan : marge d'images, pas d'images, plage personnalisée, nommage par jetons, versionnage, métadonnées.
- EXR multicouche avec fenêtre de données et d'affichage ; couches par masque d'objets ; toutes les caméras du plan.
- Validation avant lancement, avec avertissements lisibles ; audio rendu hors ligne, déterministe ; encodeur externe.

Navigation :
- Chaîne éprouvée : voxélisation, régions, contours, polygones ; tuiles ; zones et coûts ; filtres ; liens ; modificateurs ; obstacles dynamiques ; invocateurs.
- Génération par tranches de temps adaptées à la charge, tâches de fond bornées.
- Suivi de chemin soigné : rayon d'acceptation dérivé de l'agent, test d'arrivée, détection de blocage, replanification.
- Diagnostic : dessin du maillage, tuiles en construction, mesures par étape de foule.
- Mass : évitement par blocs d'entités, grille de hachage multi-niveaux.

## 14. Exigences et questions pour le design

**Exigences.**

- **EX-1.** Le temps d'une séquence est exact pour 23,976, 24, 25, 29,97, 30, 48, 50, 59,94, 60 et 120 images par seconde : aucune image n'est perdue ni déplacée sur 24 h (CL-1, CL-2, `SEQ-F3`). DEC-181 pose déjà le cadre.
- **EX-2.** Le temps ne déborde pas à 24,8 h ; la plage admise est dite (CL-2).
- **EX-3.** L'écriture d'une séquence dans l'image a un point déclaré, avant ou après l'animation et la physique ; une écriture tardive ne l'écrase pas en silence (`SEQ-F5`).
- **EX-4.** Les événements sortent triés, **dans un ordre stable** à instant égal, dans les deux sens, sans doublon sur un saut, sans événement perdu sur une boucle (CL-4, CL-5).
- **EX-5.** L'état avant animation est rendu à l'arrêt, par propriété, sans écrire dans le document (019 EX-36).
- **EX-6.** La profondeur des sous-séquences et les cycles sont gérés : réglage de profondeur, cycle refusé à l'édition **et** au chargement (CL-7).
- **EX-7.** La règle de priorité entre séquence mère et sous-séquence est écrite en une phrase et testée (CL-6).
- **EX-8.** Chaque forme de fondu de caméra est tenue ou refusée avec un message ; aucune ne devient autre en silence (CL-8).
- **EX-9.** La vue d'une séquence vise un joueur local nommé ; plusieurs vues locales sont possibles (CL-9, `SEQ-F7`).
- **EX-10.** Une séquence jouée par un serveur est rejouée chez les clients au même temps de séquence ; l'écart toléré est un réglage (CL-11, DEC-136).
- **EX-11.** L'évaluation d'une séquence ne coûte rien quand elle est en pause ou arrêtée ; elle n'alloue rien dans un système chaud (D4, D16).
- **EX-12.** Les phases coûteuses de la purge peuvent s'étaler sous budget ; le budget a une valeur par défaut déclarée (`SEQ-F4`).
- **EX-13.** Le rendu d'un film évalue un instant donné **sans l'historique du jeu** : même instant, même image, au bit près sur une machine (brief du chantier ; CL-12, `SEQ-F1`). Les effets à état se préchauffent dans un historique propre, jamais par un rejeu du monde.
- **EX-14.** Un travail de film se reprend après coupure sans refaire les images écrites ; la reprise est vérifiée.
- **EX-15.** Aucun réglage forcé de qualité ne passe par une variable globale : un rendu de film a son propre profil de qualité (`SEQ-F2`).
- **EX-16.** Le rendu de film fonctionne sur toutes les plateformes qui ont une carte graphique ; chaque sortie vidéo dit sa plateforme, et le repli est visible (`SEQ-F9`, DEC-148). Un seul chemin de rendu, lancé sans fenêtre, avec progression et fichiers lisibles (019 `ANI-F27`).
- **EX-17.** Le maillage de navigation se met à jour à l'exécution sans reconstruire la tuile entière à chaque changement, sans collecte sur le fil de jeu qui dépasse un budget déclaré (`NAV-F1`).
- **EX-18.** Les requêtes de chemin se répartissent sur plusieurs fils ; le fil de jeu ne les attend jamais (`NAV-F3`).
- **EX-19.** Le nombre d'agents d'une foule n'est pas fixé à la création ; l'évitement tourne sur plusieurs fils et à budget (`NAV-F2`).
- **EX-20.** Toute valeur de navigation (cellule, tuile, rayon, hauteur, pente, marche, zones, nœuds de recherche, agents, voisins) est un réglage déclaré, avec un seul défaut (`NAV-F4`, règle n°4).
- **EX-21.** Une recherche à longue distance par niveaux existe dans le cas par défaut (`NAV-F5`).
- **EX-22.** Un chemin trop long, ou un but hors maillage, a une issue décrite : chemin partiel, échec, motif (CL-15).
- **EX-23.** Les liens de navigation ont un état (ouvert, fermé, coût) qui change sans refaire de tuile.
- **EX-24.** Séquenceur, film et navigation sont des modules au choix du projet (DEC-101) ; toute action et tout état de la section 16 est une commande ou une lecture enregistrée (règle n°3).

**Questions.**

- **Q-1.** Cette spec et le design suivant couvrent-ils séquenceur, film et navigation ensemble ? Ou la navigation passe-t-elle à son chantier ?
- **Q-2.** À quel étage de l'image la séquence écrit-elle : avant l'animation et la physique, entre les deux, ou après ? Qui peut encore écrire après elle ?
- **Q-3.** Une séquence joue-t-elle sur une copie de la scène, comme DEC-335 le dit pour l'animation, ou sur la scène vivante dans le jeu ? Qu'est-ce qui change à l'arrêt ?
- **Q-4.** Quelles pistes la première version livre-t-elle, parmi les plus de quarante types que lit l'app de référence ?
- **Q-5.** Une sous-séquence a-t-elle une profondeur maximale ? Un cycle se refuse-t-il à l'édition, au chargement, ou aux deux ?
- **Q-6.** Un plan de caméra vise quelle vue : un joueur nommé, toutes, la première ? Que fait-il en jeu à plusieurs vues ?
- **Q-7.** Quel ordre fixe-t-on entre deux événements du même instant ?
- **Q-8.** Le film évalue-t-il la séquence sur un monde isolé ou sur le monde du jeu ? Que devient un effet à état (particules, tissu) ?
- **Q-9.** Comment le film reprend-il après coupure : par image écrite, par plan, par travail entier ?
- **Q-10.** La navigation vit-elle dans un maillage unique, ou un par profil d'agent ? Combien de profils à la fois ?
- **Q-11.** Le maillage est-il cuit avec le monde et corrigé à l'exécution, ou entièrement cuit ? Quel budget de correction par image ?

## 15. Limites de cette spec

Lu : lecteur, gestionnaire de tick, purge, courbes, réglages de section, biais, événements, coupures de caméra, seuil audio, temps par défaut, caméra de cinéma, cœur du rendu de film, navigation (génération, requêtes, suivi, foule Detour), constantes de Mass. Détail : trace locale.

Non lu ou incertain :

- Chaque piste une à une ; apparitions d'objets ; liaisons dynamiques ; conditions et variantes ; déformation du temps ; interrogation sans lecture ; mode de fin par défaut livré ; poignées de clés hors éditeur.
- Le rendu par graphe nœud par nœud ; l'exécuteur à processus neuf ; toute reprise après coupure ; le coût d'une recompilation.
- Navigation : liens de saut, volumes de modificateurs, filtres, durées des tranches de temps, mémoire par tuile, taille de grille maximale, chemin partiel, option des grappes de liens, perception, objets intelligents, MassCrowd et Zone Graph.
- Aucune mesure : tous les coûts sont des constats de lecture.
- Dépendances : le document de séquence est celui de P1 (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/`) ; le clip est une section de séquence (019, DEC-335) ; le son est daté sur le temps de séquence (020) ; les requêtes de collision viennent de la physique ; les cellules du monde viennent de P6.

## 16. Actions et états pilotables

Règle : `docs/regles/09-tout-pilotable.md`.

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| jouer, jouer à l'envers, pause, arrêt, aller à un temps, jouer jusqu'à, finir ; temps, durée, état | action, lecture | code, script visuel, éditeur | oui | pas de commande de console lue [à vérifier] |
| vitesse, boucles, début, pause à la fin, mode de fin ; intervalle de tick, budget, tick en pause | réglage | éditeur, code | oui | valeurs du code |
| événements d'une piste ; coupure de caméra | événement, action | code de la scène ; piste, code | partiel | fil de jeu ; un seul joueur |
| cadence, résolution de tick, horloge, verrou d'affichage | réglage | éditeur, configuration du projet | oui | trois endroits |
| réseau : seuils de recalage et de lissage ; tolérance de dérive du son | réglage | variables de console | oui | 200 ms, 50 échantillons, 5 s ; 0,5 s |
| ajouter piste, clé, section, sous-séquence | action | éditeur, script d'éditeur | partiel | voir 019 §17.10 |
| créer, lancer, suivre, annuler un travail de film | action, lecture | éditeur, ligne de commande, script et Python | partiel | processus neuf : code de retour et journal seulement ; pas de reprise lue |
| configuration de film (sortie, échantillons, tuiles, réchauffe, formats, jetons) ; surcharges de jeu | réglage | éditeur, fichier de configuration | oui | environ 35 valeurs de surcharge |
| reconstruire le maillage, verrouiller ou libérer la génération ; mode de génération | action, réglage | éditeur, console, code, configuration | oui | statique par défaut |
| cellule, tuile, rayon, hauteur, pente, marche, régions ; nœuds de recherche | réglage | configuration du projet | oui | code et configuration se contredisent ; heuristique 0,999 en dur |
| zones et coûts, filtres, invocateurs et leurs rayons | réglage | assets, composant, code | partiel | 64 zones (figé) |
| requête de chemin (synchrone, en file), test d'accès, demande de déplacement, état du suivi | action, lecture | code, script visuel, acteur d'essai | oui | |
| foule : agents, rayon maximal, voisins, murs, profils d'évitement, intervalles | réglage | configuration du projet | oui | 50, 100 cm, 6, 8 |
| dessin du maillage, tuiles en construction, mesures de foule | lecture | console, éditeur | partiel | affichage seulement |

**Valeurs figées dans le code qui gênent.** 64 zones ; identifiant de polygone de 64 bits ; 2^20 tuiles au plus ; heuristique 0,999 ; numéro d'image entier de 32 bits ; sous-trame flottante de 32 bits ; encodeur MP4 propre à Windows ; clé de vue unique ; fondu de caméra limité aux formes polynomiales.

