# Spec — Audio (du déclenchement d'un son à la carte son)

| | |
|---|---|
| **Chantier** | P6b |
| **Statut** | BROUILLON |
| **Version UE lue** | 5.8 |
| **Date** | 2026-11-16 |
| **Modules UE parcourus** | Engine (partie audio), AudioMixer, AudioMixerCore, AudioMixerCoreAudio, AudioMixerAudioUnit (survol, iOS), AudioExtensions, AudioPlatformConfiguration, SignalProcessing (en-têtes), Core (plateforme Apple, threads), Launch (démarrage) |
| **Design associé** | `docs/design/audio.md` |

## 1. Périmètre

Cette spec décrit la chaîne audio d'Unreal Engine 5.8 de bout en bout : le gameplay qui
demande un son, la gestion des voix côté jeu (priorités, concurrence, virtualisation,
atténuation, occlusion), le passage des ordres vers le mélangeur, le rendu par blocs, les
bus de mixage (sous-mix), le décodage et le streaming des fichiers, et enfin le rappel du
périphérique macOS qui remet les échantillons à la carte son.

Elle suit la cible macOS d'abord. Windows et Linux ne sont cités que lorsque le
comportement diffère de façon utile. Les plateformes mobiles et consoles sont ignorées.

Hors périmètre, couvert ailleurs : le chargement d'assets en général
(`assets-chargement-et-streaming`), le système de tâches (`core-taches-threads`), la
boucle de frame (`core-boucle-de-frame`). Les graphes sonores procéduraux (cues, MetaSounds,
synthés) ne sont décrits que par leur rôle : ils produisent des « instances de lecture »
ou des flux d'échantillons que la chaîne ci-dessous consomme. Les horloges quantifiées
(Quartz), la capture micro, AudioLink et les formats ambisoniques sont cités mais pas
détaillés.

## 2. Rôle du système

Le système audio d'Unreal :

1. **reçoit** des demandes de lecture du gameplay (son 2D, son à une position, composant
   audio attaché à un objet, son d'interface) ;
2. **décide** quels sons sont réellement joués, avec un nombre de voix limité, des
   priorités, des règles de concurrence et une virtualisation des boucles inaudibles ;
3. **calcule** pour chaque son l'atténuation par la distance, le panoramique, le filtrage
   par absorption de l'air, l'occlusion par un rayon, l'envoi de réverbération et les
   ajustements de catégorie ;
4. **transmet** les paramètres résultants au moteur de mélange par une file de commandes ;
5. **décode** les fichiers (compressés en mémoire ou diffusés en flux depuis le disque) en
   blocs d'échantillons ;
6. **mélange** les voix par blocs de durée fixe, puis les envoie dans un arbre de bus
   (sous-mix) portant effets, réverbération et égaliseur ;
7. **livre** le résultat au périphérique de sortie via un rappel temps réel ;
8. **suspend, fond et coupe** proprement à la pause du jeu, à l'arrêt et au changement de
   périphérique.

Le reste du moteur dépend de lui pour : le retour d'état vers le gameplay (fin de son,
enveloppe, temps de lecture), les volumes par catégorie, la pause, et l'effet des volumes
audio du monde (réverbération par zone).

## 3. Vocabulaire

| Terme public UE | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Audio Mixer | moteur de mélange par blocs, côté rendu | Seul moteur actif en 5.8 ; l'ancien moteur par plateforme n'est plus utilisé. |
| Audio Device | contexte audio (une instance par monde ou par fenêtre d'aperçu) | Possède écouteurs, sons actifs, voix, catégories. |
| (pas de terme public) | son demandé et en cours de vie, côté jeu (« son actif » dans cette spec) | Un par demande de lecture ; peut produire plusieurs instances de lecture. Notion interne : nom neutre choisi ici. |
| (pas de terme public) | voix candidate : une onde à lire avec ses paramètres du moment (« instance de lecture » dans cette spec) | Triée par priorité pondérée par le volume. Notion interne : nom neutre choisi ici. |
| Source (voix) | emplacement de lecture réel dans le mélangeur | Nombre borné (32 par défaut). |
| Audio Component | composant attaché à un objet, qui joue et suit un son | Pas d'activité propre par frame. |
| Sound Class | catégorie hiérarchique de sons (musique, effets, voix, interface) | Porte volume, hauteur, filtre, échelle de distance. |
| Sound Mix | jeu d'ajustements temporaires de catégories, avec fondus | Sert au ducking et aux ambiances. |
| Submix | bus de mixage, en arbre, avec effets | Chaque voix envoie vers un ou plusieurs sous-mix. |
| Sound Attenuation | profil d'atténuation et de spatialisation d'un son | Forme, courbe, filtre d'air, occlusion, focus, réverbération. |
| Sound Concurrency | groupe de limitation de sons simultanés | Règle de résolution quand le groupe est plein. |
| Virtualization | maintien en vie logique d'une boucle sans voix réelle | Boucles seulement. |
| Stream Caching | cache de morceaux de fichiers compressés diffusés en flux | Cache à éviction du moins récemment utilisé. |
| Quartz | horloges et commandes quantifiées sur l'horloge audio | Rôle seulement. |
| Audio Insights | outil d'analyse audio de l'éditeur | Graphique ; s'appuie sur des traces. |

## 4. Flux de bout en bout

### Flux A — un son d'impact joué à une position, en jeu

Deux cas selon le contexte (voir section 6). Dans un jeu (hors éditeur), la configuration
de base livrée active le « thread audio » : la logique de voix s'exécute alors dans une
chaîne de tâches séparée du thread de jeu. Dans l'éditeur, il est toujours inactif : la
logique audio s'exécute sur le thread de jeu. Le déroulé ci-dessous vaut pour les deux ;
seul le contexte d'exécution des étapes de gestion des voix change.

1. **Thread de jeu, pendant la simulation.** Le gameplay demande un son à une position (ou
   un composant audio démarre). Le moteur vérifie que le monde autorise l'audio, calcule la
   distance audible maximale et, pour un son court, rejette tout de suite la demande si
   elle est hors de portée de tous les écouteurs. Il construit un objet « son actif »
   (allocation partagée, remplie champ par champ : volume, hauteur, priorité, profil
   d'atténuation, concurrence, paramètres, envois vers bus) et l'ajoute au périphérique.
2. **Admission.** Une boucle hors de portée est tout de suite mise en virtualisation. Sinon
   la règle de concurrence du son est évaluée : le son peut être accepté, évincer un plus
   ancien, ou être refusé. S'il est refusé et que c'est une boucle, il est virtualisé ;
   sinon la demande est perdue (le gameplay est averti d'un échec de départ).
3. **Fin de frame, thread de jeu (ou thread audio si activé).** La mise à jour audio est
   appelée une seule fois par frame, après le rendu (car le rendu fixe la position de
   l'écouteur). Dans l'ordre : pause/reprise, effets des volumes audio du monde,
   propriétés des catégories et mixes, virtualisation des boucles devenues inaudibles,
   matrices de l'écouteur.
4. **Collecte des voix.** Pour chaque son actif (sur une copie du tableau), le moteur
   calcule les paramètres : atténuation de distance, azimut pour le panoramique, filtre
   d'absorption, occlusion (une demande de rayon, voir section 9), envoi de réverbération,
   puis « parcourt » le graphe sonore pour produire les instances de lecture. Les
   règles de concurrence retirent ce qui dépasse. Le tout est trié par priorité multipliée
   par volume ; les N meilleures, avec N le nombre maximal de voix, restent actives.
5. **Arrêt des voix perdantes, démarrage des gagnantes.** Une voix retirée reçoit un
   fondu d'arrêt de 512 échantillons (environ 10 ms). Une voix gagnante demande une source
   libre ; si aucune n'est libre, la plus ancienne en cours d'arrêt est coupée net.
6. **Préparation du fichier.** Si l'onde n'est pas encore prête (en-tête compressé non
   analysé, ou premier bloc non décodé), l'initialisation est repoussée : l'état « pas
   prêt » est ré-évalué à **chaque frame suivante**. Le premier bloc décodé en cache
   (2 blocs précalculés par défaut sur macOS) permet de partir sans attendre un décodage.
7. **Envoi au mélangeur.** À l'initialisation puis à chaque mise à jour, chaque
   paramètre modifié (volume, hauteur, atténuation, carte de canaux de panoramique,
   filtres, envois vers sous-mix et bus, effets) devient une commande distincte, empilée
   dans un double tampon de commandes protégé par un verrou. Une comparaison de
   tolérance évite d'envoyer des valeurs inchangées.
8. **Relève.** Le tampon n'est basculé vers le côté rendu que lorsque le thread de rendu a
   fini de vider l'autre côté. Il y a donc au plus une relève par bloc rendu et au plus une
   par frame de jeu.
9. **Thread de rendu, début du bloc suivant.** Il exécute toutes les commandes relevées,
   puis calcule le bloc : les voix sont rendues en parallèle (tâches de haute priorité sur
   le pool de tâches partagé, avec attente bloquante du thread de rendu), chacune lisant
   ses blocs décodés, rééchantillonnant si la hauteur change, appliquant volume, filtres,
   atténuation et carte de canaux. Puis l'arbre des sous-mix est traité en série, de
   l'enfant au parent, jusqu'au sous-mix principal. Les valeurs sont bornées entre -1 et 1.
10. **Mise en file.** Le bloc (1024 échantillons par canal) est poussé dans un tampon
    circulaire de deux blocs de capacité.
11. **Rappel du périphérique (thread temps réel de CoreAudio).** Il demande 256 échantillons
    à la fois. Il copie depuis le bloc en cours ; quand le bloc est épuisé, il en dépile un
    autre du tampon circulaire, applique le fondu global éventuel, et signale au thread de
    rendu qu'il y a de la place. Si le tampon était vide, un bloc de zéros est joué
    (sous-alimentation).
12. **Retour vers le jeu.** Fin de son, enveloppe, temps de lecture reviennent au thread de
    jeu par une file d'événements ; ils sont appliqués au tick suivant.

### Flux B — rien ne joue, rien ne change

Le périphérique reste ouvert et le thread de rendu continue de tourner : il se réveille à
chaque bloc consommé, lance une tâche de planification qui n'a aucune étape à exécuter,
attend sa fin, traite les sous-mix (qui s'auto-désactivent après un délai de silence),
remplit un bloc de zéros et le met en file. Côté jeu, la mise à jour audio s'exécute quand
même à chaque frame (catégories, volumes audio, sous-systèmes, périphérique) même sans
aucun son actif.

### Flux C — chemin d'erreur : retard de décodage ou de lecture disque

Un fichier diffusé en flux demande le morceau suivant au cache ; s'il n'est pas chargé, la
lecture est lancée en asynchrone et le décodeur **remplit de zéros** le bloc demandé (un
trou audible), tout en relevant la priorité de la lecture au maximum. Côté décodage, le
thread de rendu attend la fin de la tâche de décodage en cours quand il a besoin du bloc
suivant : si la tâche est en retard, **tout le mélange attend**, et la sous-alimentation
au niveau du périphérique en découle. Au bout d'un délai de plusieurs secondes sans réveil
du matériel, le mélangeur demande un échange de périphérique forcé.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | Demande de lecture (son, position, volume, hauteur, atténuation, concurrence, paramètres) | Gameplay, composants audio | Événementielle | Chaque demande alloue un son actif complet. |
| entrée | Mise à jour de transformée d'un composant attaché | Scène | À chaque déplacement | Une commande par déplacement, avec copie de la transformée. |
| entrée | Position/orientation des écouteurs | Rendu / caméra | 1 par frame | La mise à jour audio doit suivre le rendu. |
| entrée | Pause du jeu, pause globale, arrière-plan | Moteur | Sur changement | Les sons d'interface continuent pendant la pause du jeu. |
| entrée | Push/pop de mix de catégories, volumes de catégories, ducking | Gameplay | Sur événement | Appliqué côté jeu ; devient volume par voix. |
| entrée | Volumes audio du monde (réverbération par zone, intérieur/extérieur) | Monde | 1 par frame | Un seul réglage de réverbération global à la fois. |
| entrée | Fichiers sonores compressés ou en flux, métadonnées de chargement | Assets, I/O | Au chargement et en flux | Voir `assets-chargement-et-streaming`. |
| entrée | Greffons (spatialisation HRTF, réverbération, occlusion, remplacement de données, modulation) | Tiers | Par bloc | Appelés sur le thread de rendu. |
| sortie | Échantillons flottants entrelacés (stéréo sur macOS) | Carte son via CoreAudio | 1 rappel toutes les 256 échantillons | Aucun multicanal sur macOS. |
| sortie | Événements : fin de son, démarrage raté, enveloppe, temps de lecture | Gameplay (thread de jeu) | Par frame | Retour par file inter-threads. |
| sortie | Analyse : crête, loudness, enveloppes, spectre de sous-mix | Outils, gameplay | Par bloc | Diffusée par délégués vers le thread de jeu. |
| sortie | Horloge audio (avance par bloc, interpolée) | Mixes, Quartz | Par bloc | Granularité de 21 ms. |

## 6. Modèle d'exécution

Quatre contextes d'exécution interviennent.

**Thread de jeu.** Il appelle les points d'entrée, construit les sons actifs, et, par
dans l'éditeur, exécute aussi toute la logique de voix. Origine de la valeur par défaut :
dans le code, l'option de « thread audio » est inactive ; mais la configuration de base
livrée l'active, et le démarrage lit cette configuration dès que le moteur n'est pas lancé en
mode éditeur, que le multithreading est permis et que la plateforme n'a pas refusé (aucune
surcharge macOS lue : la plateforme accepte par défaut). Valeur effective : **active dans un
jeu, inactive dans l'éditeur**, sur macOS comme ailleurs ; aucune configuration macOS ne la
surcharge. Quand elle est inactive, « envoyer au thread audio » signifie exécuter sur place.
La mise à jour audio est appelée une fois par frame et, quand l'option de synchronisation
est active (valeur par défaut du code ; aucune configuration livrée ne la change), le moteur
attend la fin de la mise à jour précédente avant d'en lancer une nouvelle : le thread de jeu
ne prend donc jamais plus d'une frame d'avance sur la logique de voix.

**« Thread audio » optionnel.** Quand il est activé, ce n'est pas un thread dédié mais une
chaîne de tâches sérialisée (un tuyau) sur le système de tâches, à priorité normale. Les
commandes venant du thread de jeu sont accumulées par lots de 128 et lancées en bloc ; un
lancement immédiat est fait quand le lot précédent n'est pas terminé. En éditeur, le
regroupement est désactivé : une tâche par commande. Cette chaîne est suspendue pendant le
ramasse-miettes pour ne pas toucher des objets en cours de collecte. Les retours vers le
thread de jeu passent par une fonction de tick enregistrée dans le groupe « avant physique ».

**Thread de rendu audio.** Un thread dédié, créé à l'ouverture du flux, priorité « la plus
haute » de l'échelle du moteur (sur plateformes Apple, une valeur de priorité de thread
ordinaire, **pas** une classe temps réel ; [à vérifier] : aucune politique d'ordonnancement
temps réel ni groupe de travail n'a été lue). Il boucle : remplir le tampon circulaire tant
qu'il y a de la place, attendre l'événement de « bloc consommé » avec un délai de sécurité
(500 à 5000 ms, 5000 par défaut ; illimité si un débogueur est attaché). Il possède l'état
des sources et exécute les commandes. Il se sert du pool de tâches partagé pour rendre les
sources en parallèle puis attend.

**Rappel du périphérique.** Thread temps réel de CoreAudio. Il possède un bloc « soumis » et
un curseur ; il ne calcule rien, il copie.

**Propriété des données.**
- Jeu : sons actifs, instances de lecture, objets sources côté jeu, catégories, mixes,
  écouteurs, virtualisation.
- Rendu : état des sources (tampons décodés, filtres, rééchantillonneur), sous-mix, bus,
  effets, horloge audio.
- Partagé sous verrou : double tampon de commandes (verrou d'index), cache de flux (un seul
  verrou global), listes d'objets référencés pour éviter leur collecte, verrou d'échange de
  périphérique pris en essai dans le rappel.

**Points de synchronisation.**
- relève du double tampon (une fois par bloc au mieux) ;
- attente bloquante du thread de rendu sur ses tâches de rendu de sources ;
- attente du thread de rendu sur la fin du décodage en cours d'une voix ;
- événement « bloc consommé » entre rappel et rendu ;
- échange de périphérique : pour macOS, non géré (voir CL-7).

**Parallélisme.** Les sources sont rendues en parallèle ; les sous-mix, les effets de sous-mix
et le mélange final sont en série. Le décodage s'exécute sur le pool général ou sur un pool
d'arrière-plan. Un planificateur de graphe lance une tâche par source et par bus avec leurs
dépendances (bus lisant une voix, voix lisant un bus) et casse les cycles.

## 7. Mémoire

- **Son actif** : un objet partagé alloué par demande, avec copie de tableaux (paramètres,
  envois, groupes de concurrence) et de tables. Une copie complète est refaite à la
  réalisation d'une boucle virtualisée.
- **Instance de lecture** : allouée à la demande par son, par onde du graphe.
- **Tableaux par frame** : copie de la liste des sons actifs à chaque mise à jour ; tableau
  des instances actives vidé et rempli ; copies de propriétés de **toutes** les catégories à
  chaque frame.
- **Commandes** : une fermeture par paramètre modifié et par voix (la plupart capturent des
  valeurs ; certaines capturent de grosses structures, comme les paramètres de
  spatialisation, par valeur). Pile de capacité initiale de 500 éléments, plafond de 10 Mo
  avant que le mélangeur déclare le rendu suspendu.
- **Par source, côté rendu** : 3 tampons flottants de blocs décodés (de 4800 échantillons
  par canal chacun, soit 100 ms à 48 kHz), plus 4 tampons de travail par bloc de rendu
  (pré-atténuation, post-atténuation, scratch d'effets, sortie) remis à zéro à chaque bloc.
- **Décodage** : une tâche asynchrone allouée par bloc décodé, un tampon entier 16 bits
  alloué et mis à zéro dans la tâche, puis converti en flottant. **Aucune** décompression
  complète en PCM n'est faite en cache : le mode de cache PCM est désactivé pour toutes les
  plateformes ; chaque lecture d'un son court **compressé** redécode. Un son stocké en
  échantillons bruts n'a rien à décoder : il est lu tel quel.
- **Précache** : 2 blocs décodés conservés par onde (hors iOS) pour partir sans attente.
- **Cache de flux** : réserve fixe de 64 Mo par défaut (valeur du code ; réglable par plateforme dans la configuration), découpée en
  morceaux compressés ; éviction du moins récemment utilisé ; certains morceaux sont
  « retenus » (le premier morceau de sons marqués).
- **Sorties** : tampon circulaire de 2 blocs de 1024 trames, tampon de dépilage remis à zéro
  à chaque dépilage.
- **Indirections sur le chemin chaud** : par voix, source → tampon partagé → file de blocs ;
  par commande, fonction polymorphe. Peu de localité entre le jeu (tableaux de pointeurs)
  et le rendu (structure par source, mais avec plusieurs tableaux séparés).

## 8. Invariants

- **INV-1** — Le rendu produit toujours des blocs de longueur fixe ; le périphérique n'est
  jamais alimenté par une longueur variable.
- **INV-2** — Seul le thread de rendu modifie l'état des sources et des sous-mix ; le jeu ne
  fait que poster des commandes.
- **INV-3** — Les commandes d'un même côté de la relève sont appliquées dans l'ordre d'émission,
  toutes au début d'un bloc ; une commande n'est jamais appliquée au milieu d'un bloc.
- **INV-4** — Le nombre de voix réellement jouées ne dépasse pas la limite configurée ; les
  voix retirées sont fondues, pas coupées net (sauf pénurie de source).
- **INV-5** — Un son d'interface continue de jouer quand le jeu est en pause ; un son de jeu
  est mis en pause sans perdre sa position.
- **INV-6** — Le premier son joué est précédé d'un fondu d'entrée global, l'arrêt d'un fondu
  de sortie global, pour éviter les claquements.
- **INV-7** — Une boucle virtualisée garde son état logique (temps de lecture, selon le mode)
  et peut être réalisée à nouveau tant qu'aucun arrêt n'a été demandé.
- **INV-8** — Les horloges de mix de catégories utilisent l'horloge audio, qui avance
  uniquement par blocs rendus.

## 9. Cas limites et pièges

- **CL-1 — Sous-alimentation.** Si le tampon circulaire est vide quand le rappel dépile,
  il joue un bloc de zéros ; un avertissement est journalisé à intervalles d'au moins 10 s,
  **depuis le rappel temps réel**. Conséquence : le blocage du rendu (décodage, tâche en
  retard, verrou) se traduit par un trou sonore global.
- **CL-2 — Commande qui n'arrive pas.** Si le thread de rendu ne vide plus la file, les
  commandes s'empilent sans borne apparente jusqu'à 10 Mo ; au-delà, un indicateur demande
  l'échange de périphérique pour tenter de « réparer ».
- **CL-3 — Son court qui démarre tard.** Un son dont l'en-tête ou le premier bloc n'est pas
  prêt n'est testé qu'une fois par frame ; si la précharge n'est pas terminée, la frame est
  perdue, puis la suivante... Le délai d'un son non préchargé est donc en frames, pas en
  millisecondes.
- **CL-4 — Départ granulaire au bloc.** Un son démarre au début du bloc de rendu qui exécute
  sa commande ; sans horloge quantifiée il n'y a pas de décalage à l'échantillon près.
  Deux sons déclenchés dans la même frame commencent ensemble, deux déclenchés dans deux
  frames peuvent commencer dans le même bloc ou à deux blocs d'écart.
- **CL-5 — Occlusion.** Un seul rayon, de la position du son vers l'écouteur, par son
  occluable, au plus toutes les 0,1 s par défaut. **Par défaut (code ; aucune configuration
  livrée ne le change), le rayon est exécuté de façon synchrone sur le thread qui met à
  jour l'audio** : le thread de jeu dans l'éditeur ou quand le thread audio est inactif, la
  chaîne de tâches audio dans un jeu où la configuration de base l'active — et alors
  l'interrogation de la scène depuis cette chaîne est un point de contact avec le monde de
  jeu qui n'a pas été suivi [à vérifier]. Une variante asynchrone fait aller-retour par le thread de jeu et le
  moteur de requêtes de scène. Le résultat n'est qu'un booléen interpolé (filtre passe-bas
  et atténuation) en 0,1 s par défaut ; l'occlusion est désactivée par défaut dans les
  profils d'atténuation. Les greffons d'occlusion remplacent ce calcul.
- **CL-6 — Réverbération.** La réverbération est un sous-mix global avec un effet à plaques ;
  les volumes audio du monde ne règlent qu'une configuration à la fois (celle de la zone la
  plus prioritaire autour de l'écouteur) ; chaque son envoie un niveau selon sa distance.
  Plusieurs écouteurs partagent la même réverbération.
- **CL-7 — macOS et changement de périphérique.** La détection de changement et le
  déplacement du flux vers un nouveau périphérique sont vides (non implémentés). Il n'y a
  qu'un seul « périphérique » exposé. Le format est forcé à deux canaux flottants. Le
  périphérique audio par défaut du système est reconfiguré pour un tampon de 256 trames
  (réglage qui touche tout le système).
- **CL-8 — Taille de bloc ignorée.** La taille de bloc demandée par le projet ou la ligne de
  commande est ignorée sur macOS : la plateforme renvoie toujours 1024, quelle que soit la
  demande (constat de code ; la configuration de base livrée déclare aussi 1024 pour macOS,
  sans effet puisque la plateforme ne la lit pas). Le **nombre de tampons en file** est à
  2 dans le code de la plateforme ; la configuration de base livrée déclare 1, mais la
  plateforme macOS ne lit pas cette configuration : valeur effective 2 par défaut. Seule la
  ligne de commande peut le changer sur macOS (elle l'emporte sur la valeur de la
  plateforme) ; la ligne de commande peut aussi demander une autre taille de bloc, mais la
  plateforme la remet à 1024.
- **CL-9 — Taux d'échantillonnage.** La lecture du taux du matériel semble utiliser un
  sélecteur de propriété qui ne correspond pas ; [à vérifier à l'exécution] : le format de
  sortie est annoncé à 48 kHz par défaut et la conversion éventuelle vers le taux réel du
  périphérique est laissée à l'unité de sortie du système.
- **CL-10 — Virtualisation.** Seules les boucles sont virtualisées. Un son court inaudible à
  la demande est rejeté ; un son court devenu inaudible en cours de lecture est simplement
  arrêté ou joué sans effet. Les boucles virtualisées sont réévaluées à une cadence de 0,1 s
  à 3 s selon leur distance.
- **CL-11 — Voix saturées.** Quand toutes les voix sont prises, l'arrêt avec fondu d'une voix
  la garde occupée environ 10 ms ; si une source est demandée entre-temps, la plus ancienne
  voix en arrêt est coupée net (clic possible).
- **CL-12 — Ordre de tri non stable.** Le tri des instances par priorité n'est pas stable ;
  deux sons de priorité équivalente peuvent permuter d'une frame à l'autre. Dans les groupes
  de concurrence, certaines règles de résolution laissent un comparateur qui répond toujours
  « vrai » ; [à vérifier] : le chemin qui l'utilise n'a pas été lu à fond.
- **CL-13 — Pause.** À la pause, les voix de jeu sont mises en pause, pas les sons d'interface
  ni ceux qui sont marqués pour jouer pendant la pause. Les temps de lecture d'un son
  d'interface avancent encore. Un son virtualisé continue de mesurer son temps.
- **CL-14 — Ramasse-miettes.** Les onde-objets en cours de précache ou de lecture sont gardés
  vivants par des listes de références ; le thread audio (s'il existe) est suspendu pendant
  la collecte. Un son dont l'objet est détruit pendant la lecture est arrêté en urgence.
- **CL-15 — Famine de flux.** Un morceau absent du cache est lu à la demande ; la voix joue des
  zéros jusqu'à son arrivée. Si le cache est plein de morceaux en cours d'usage, l'insertion
  échoue et la lecture échoue.
- **CL-16 — Seuil de tolérance de commande.** Le seuil de comparaison qui évite d'envoyer des
  valeurs inchangées dépend du remplissage de la file, mais le calcul du remplissage divise
  deux entiers : le seuil ne prend donc que deux valeurs (aucun remplissage, ou plein).

## 10. Coûts observés

Constats de lecture, aucune mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Mise à jour audio (collecte, tri, atténuation, concurrence, boucle sur les sources) | travail sur le thread de jeu dans l'éditeur ; sur la chaîne de tâches audio dans un jeu | Chaque frame | Nombre de sons actifs et de voix |
| Copie du tableau des sons actifs et des propriétés de toutes les catégories | allocation, travail inutile | Chaque frame | Sons actifs, catégories |
| Tri de toutes les instances de lecture, comparateur qui recalcule le volume pondéré | travail inutile | Chaque frame | n log n sur les instances |
| Rayon d'occlusion synchrone | travail sur le thread de jeu, appel à la scène | Toutes les 0,1 s par son occluable | Nombre de sons occluables |
| Une fermeture allouée par paramètre modifié par voix | allocation, verrou (verrou d'index à chaque ajout) | Chaque frame et chaque voix active | Voix × paramètres |
| Verrou du double tampon à chaque commande | verrou | Chaque commande | Nombre de commandes |
| Création d'un son actif | allocation | Chaque demande | Taux de demandes |
| Tâche de rendu par source plus une tâche « maître » avec attente | thread, tâche, allocation | Chaque bloc (47 fois par seconde environ) | Voix actives |
| Remise à zéro de 3 à 4 tampons par source et par bloc | travail inutile | Chaque bloc | Voix |
| Décodage par blocs de 4800 trames | thread (pool), allocation, conversion | Chaque 100 ms par voix en lecture | Voix compressées |
| Redécodage à chaque lecture d'un son court compressé (pas de cache PCM ; les sons bruts n'en ont pas besoin) | travail refait | Chaque lecture | Taux de déclenchement |
| Attente du thread de rendu sur le décodage | verrou, attente | Au changement de bloc d'une voix | Voix, charge du pool |
| Verrou unique du cache de flux | verrou | À chaque accès de morceau par un décodeur | Voix en flux |
| Sous-mix en série | thread | Chaque bloc | Profondeur de l'arbre, effets |
| Thread de rendu réveillé sans son | thread, tâche | Chaque bloc, toujours | Fixe (≈ 47 par seconde) |
| Précache synchrone en dernier recours | I/O et CPU sur le thread appelant | Premier usage d'une onde non prête | Taille de l'onde |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `AUD-F1` | Latence de bout en bout structurellement longue et cadencée par blocs | Mise à jour audio une fois par frame ; double tampon de commandes relevé au plus une fois par bloc ; bloc de rendu de 1024 trames ; file de sortie de 2 blocs ; tampon matériel de 256 trames | Des bornes sommées : au moins environ 43 ms entre le calcul d'un bloc et son écoute, plus jusqu'à environ 21 ms d'attente de la relève, plus jusqu'à une frame de jeu avant la relève, plus un nombre de frames d'attente de préparation du fichier. Le minimum ne diminue pas quand le CPU est plus rapide (valeurs dérivées des constantes lues, non mesurées) | D15 | haute |
| `AUD-F2` | Réglages de latence ignorés sur macOS | Taille de bloc codée en dur à 1024 ; nombre de tampons à 2 par défaut (la configuration de base livrée en déclare 1 mais la plateforme ne la lit pas ; seule la ligne de commande le change) ; tampon matériel imposé au périphérique système | Le projet ne peut pas réduire la taille de bloc par réglage ; il ne peut changer le nombre de tampons que par la ligne de commande ; changer le tampon du périphérique affecte les autres applications | D15 | haute |
| `AUD-F3` | Le rendu audio dépend du pool de tâches du jeu | Le thread de rendu lance des tâches de haute priorité sur le pool partagé et attend ; le code documente un interblocage avec les workers | Un pic de charge du jeu retarde le rendu audio, risque d'interblocage, inversion de priorité | D2 | haute |
| `AUD-F4` | Le décodage peut bloquer le mélange entier | Le thread de rendu attend la fin de la tâche de décodage d'une voix au changement de bloc ; la tâche part sur le pool général ou d'arrière-plan | Une seule voix en retard fait manquer le bloc pour toutes les autres : trou global | D13 | haute |
| `AUD-F5` | La logique de voix tourne dans la frame de jeu dans l'éditeur, et reste liée à la frame dans un jeu | Dans le code, le thread audio est inactif par défaut ; la configuration de base livrée l'active, et le démarrage la lit hors éditeur : valeur effective **active dans un jeu, inactive dans l'éditeur**. Ce « thread » est une chaîne de tâches sérialisée sur le pool partagé, à priorité normale ; la mise à jour est appelée en fin de frame et le thread de jeu attend la fin de la précédente (synchronisation active par défaut) ; occlusion synchrone ; chaîne suspendue pendant la collecte | Dans l'éditeur, le coût audio s'ajoute à la frame et croît avec les sons : la gêne y est forte (haute pour l'éditeur) ; la gravité retenue est celle d'un jeu livré. Dans un jeu, le coût quitte le thread de jeu mais reste cadencé par la frame et dépendant du pool partagé (voir AUD-F3) : une frame longue retarde la logique de voix, la collecte la suspend | D2 | moyenne |
| `AUD-F6` | Allocations sur le chemin chaud | Un son actif et ses instances par demande, une fermeture par paramètre et par voix, une tâche et un tampon par bloc décodé, copies de tableaux par frame, tâches lancées par bloc | Pression d'allocation proportionnelle au nombre de sons et de frames ; contention possible d'allocateur sur le thread de rendu | D4 | haute |
| `AUD-F7` | Redécodage permanent des sons courts compressés | Le cache PCM est désactivé pour toutes les plateformes ; toute onde compressée est décodée à chaque lecture (les ondes stockées en échantillons bruts ne se décodent pas) | CPU et allocations répétés pour les effets compressés très fréquents ; le contournement (stocker brut) coûte de la mémoire et du disque | D4 | moyenne |
| `AUD-F8` | Coût fixe quand rien ne joue | Flux ouvert en permanence, thread de rendu qui lance une tâche à chaque bloc, mise à jour audio par frame même sans son | Réveils continus à environ 47 Hz et travail par frame sans effet | D16 | moyenne |
| `AUD-F9` | Rappel temps réel non strictement temps réel | Le rappel prend un verrou en essai, remet à zéro un tampon de 8 Ko, signale un événement (appel système), peut journaliser | Risque de gigue ou d'inversion dans le thread le plus sensible ; priorité de rendu non temps réel | D15 | moyenne |
| `AUD-F10` | Support macOS incomplet | Aucun changement de périphérique, stéréo seulement, un seul périphérique, lecture du taux à vérifier | Casque ou interface branché en cours de jeu : comportement non géré ; pas de multicanal | hors liste | haute |
| `AUD-F11` | Virtualisation partielle | Virtualisation limitée aux boucles ; un son court inaudible est rejeté ou arrêté | Perte de sons brefs et d'état ; comportement différent entre boucle et ponctuel | hors liste | moyenne |
| `AUD-F12` | Couplage fort aux objets assets et à leur collecte | Les décodeurs, tampons et listes de références dépendent des objets onde ; le thread audio est suspendu pendant la collecte ; retour au jeu par identifiants | Cycles de vie fragiles, attentes sur la collecte, impossibilité d'isoler le rendu | D1 | moyenne |
| `AUD-F13` | Occlusion rudimentaire et mal placée | Un seul rayon par son, synchrone par défaut, résultat booléen ; occlusion désactivée par défaut | Pas de diffraction ni de transmission ; coût sur le thread de jeu ; changements perçus par à-coups interpolés | hors liste | moyenne |
| `AUD-F14` | Famine de flux traitée par du silence | Morceau absent du cache : zéros dans le flux, relèvement de priorité de lecture | Trous audibles ; verrou global du cache contesté par tous les décodeurs | D13 | moyenne |
| `AUD-F15` | Départ non précis à l'échantillon et temps de mix cadencés par bloc | Les commandes s'appliquent au début d'un bloc ; l'horloge audio avance par bloc | Granularité de 21 ms sur les départs et les fondus de mix | D15 | basse |
| `AUD-F16` | Tri instable et seuil de commandes binaire | Tri non stable des voix, division entière sur le remplissage de file | Permutations de voix de même priorité, comportement de régulation inattendu | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- **Rendre dans un thread séparé relié au rappel par un tampon circulaire à deux blocs,
  sans maîtrise de la latence** : choix historique pour que le mélange lourd ne s'exécute
  pas dans un rappel temps réel, mais il fige au moins deux blocs de retard.
- **Un seul « bloc » unique pour toutes les voix, en pool partagé** : contrainte de l'ancien
  découpage en tâches ; elle lie l'audio à la charge du jeu.
- **Tout le système audio décidé côté jeu à chaque frame** : le tri et les décisions de
  voix suivent la cadence de la frame (variable), pas celle de l'audio (fixe).
- **Une fermeture par paramètre** : simple à écrire, coûteuse à exécuter.
- **Désactiver le cache PCM par principe** : économise la mémoire sur console, coûte du CPU
  partout.
- **Régler le tampon matériel du périphérique système** : effet de bord global.
- **Interdire la virtualisation aux sons courts** : produit des sons coupés sans fil
  conducteur.
- **Une réverbération globale pilotée par la zone de l'écouteur** : simplification qui
  empêche toute réverbération locale à la source.
- **Un thread audio « logique » en tuyau de tâches suspendu par la collecte** : couple
  l'audio au ramasse-miettes.

## 13. Ce qu'Unreal fait bien : la barre à dépasser

- **Isolation du rappel du périphérique.** Le rappel ne calcule rien ; le mélange peut
  utiliser des verrous et des tâches sans toucher le thread temps réel. Le modèle est
  robuste, y compris face à un rendu en retard (sous-alimentation traitée proprement).
- **Fondus globaux d'entrée et de sortie**, et fondus d'arrêt de voix : aucun claquement au
  démarrage, à l'arrêt ou à l'éviction.
- **Gestion des voix riche et testée** : priorité pondérée par le volume, plusieurs règles de
  concurrence (arrêter le plus ancien, le plus loin, le plus faible, empêcher le nouveau),
  volumes de « ducking » entre sons concurrents, temps de redéclenchement, limitation par
  propriétaire.
- **Virtualisation des boucles** avec trois modes de reprise (rejouer depuis le début,
  chercher la bonne position, continuer sans voix) et cadence de réévaluation graduée.
- **Planificateur de graphe de rendu** qui ordonne sources et bus avec leurs dépendances et
  casse les cycles.
- **Arbre de sous-mix avec auto-désactivation** des branches silencieuses, envois pré et post
  atténuation, effets, analyse (loudness, crête, enveloppe, spectre) et enregistrement.
- **Catégories de sons et mixes** : ergonomie claire pour les volumes par catégorie et le
  ducking.
- **Flux avec anticipation du morceau suivant**, priorité de lecture relevée à la famine,
  premier morceau conservé ou préchargé selon une politique par asset, cache de taille
  bornée.
- **Outillage** : traces, statistiques, solo et muet par son/sous-mix/catégorie, Audio
  Insights, journal des échecs de cache, détecteur de blocage avec diagnostic de la phase du
  rendu.
- **Extension** : greffons de spatialisation, d'occlusion, de réverbération et de modulation
  avec des contrats clairs.

## 14. Exigences et questions pour le design

### Exigences

- **EX-1** — Le rappel du périphérique ne prend aucun verrou, n'alloue pas, ne journalise
  pas et ne fait aucun appel bloquant ; la sous-alimentation est comptée sans écriture
  dans un journal.
- **EX-2** — La latence de bout en bout (événement de jeu → son audible) a un budget chiffré
  par composant (jeu, file, rendu, file de sortie, matériel), est mesurée par un banc sur la
  machine de référence et est lisible à l'exécution.
- **EX-3** — La taille de bloc et le nombre de blocs en file sont réglables et réellement
  honorés sur macOS ; le design dit le compromis entre latence et marge de sécurité.
- **EX-4** — Le passage des commandes du jeu vers le rendu n'alloue pas, ne prend pas de
  verrou sur le chemin du jeu, et n'impose pas d'attendre une relève périodique : une
  commande est appliquée au prochain bloc.
- **EX-5** — Le rendu audio ne dépend d'aucune attente sur les tâches du jeu ; la charge du
  jeu ne peut pas retarder un bloc.
- **EX-6** — Le décodage ne bloque jamais le rendu : un retard de décodage produit au pire un
  silence local à une voix, signalé, jamais un trou global.
- **EX-7** — Zéro allocation sur le chemin de rendu et sur le chemin de commande, prouvé par
  test (D4).
- **EX-8** — Coût nul (ou proche de zéro) quand rien ne joue : pas de réveil inutile, pas de
  tâche lancée, pas de travail par frame (D16).
- **EX-9** — Les décisions de voix (priorité, concurrence, virtualisation) sont
  déterministes et stables, expliquables par un journal de décision.
- **EX-10** — Tout son, court ou long, peut être virtualisé ou rejeté selon une règle
  déclarée, avec un motif lisible.
- **EX-11** — Le calcul d'occlusion ne s'exécute pas sur le thread qui rend ou qui joue ; son
  résultat est versionné et ses échecs sont visibles.
- **EX-12** — Le changement de périphérique, de nombre de canaux et de taux d'échantillonnage
  sur macOS est géré sans perte du mix ni redémarrage.
- **EX-13** — La pause de jeu et la pause audio sont distinctes ; les sons d'interface ne
  dépendent pas de la pause du jeu.
- **EX-14** — Le streaming de fichiers longs utilise des I/O asynchrones, un tampon d'avance
  borné et mesurable, et une mémoire bornée ; il ne bloque ni le jeu ni le rendu.
- **EX-15** — Le mélangeur n'a aucune dépendance au cycle de vie des assets du jeu : il
  travaille sur des données qu'il possède.
- **EX-16** — Les volumes par catégorie et les sous-mix sont modifiables en direct, sans clic
  (interpolation), et lisibles par commande.
- **EX-17** — Toute action audio listée en section 16 est une commande enregistrée (règle
  de pilotage) ; l'état d'audio (voix actives, sous-alimentations, temps de rendu, latence)
  est interrogeable.

### Questions

- **Q-1** — Faut-il rendre le mélange dans le rappel du périphérique ou garder un thread de
  rendu séparé ? Quel gain de latence face à quel risque (verrous, tâches, décodage) ?
- **Q-2** — Quelle taille de bloc par défaut, et faut-il un bloc variable pour s'adapter au
  matériel ?
- **Q-3** — Comment le jeu lit-il l'état de lecture (fin de son, position, enveloppe) sans
  verrou et sans retard d'une frame ?
- **Q-4** — Quel propriétaire pour l'occlusion : le monde, le thread audio ou un service
  dédié ? À quelle cadence, avec quelle interpolation ?
- **Q-5** — Les sons courts sont-ils décodés une fois en mémoire ou décodés à chaque
  lecture ? Quel seuil entre « résident » et « diffusé » ?
- **Q-6** — Le graphe de bus et de sous-mix est-il statique (déclaré au chargement) ou
  dynamique (modifiable en jeu) ? Qui décide de la désactivation des branches silencieuses ?
- **Q-7** — La spatialisation par défaut est-elle un panoramique par azimut, ou faut-il
  prévoir dès la conception l'élévation, une spatialisation binaurale ou ambisonique ?
- **Q-8** — Où placer les décisions de priorité et de concurrence : avant le rendu, côté jeu,
  ou à l'intérieur de la boucle du rendu à chaque bloc ?
- **Q-9** — Quelle politique de dégradation quand le rendu dépasse son budget (couper les
  voix les moins audibles, abaisser la qualité des filtres, ignorer des effets) ?
- **Q-10** — Quelle précision de départ demande le gameplay (échantillon, bloc, frame) et
  quelle API de quantification est utile ?
- **Q-11** — Comment mesurer la latence de bout en bout sur la machine de référence
  (boucle de retour, horodatages) pour la publier avec commande, machine et commit ?
- **Q-12** — Comment gérer l'enregistrement de l'audio en temps non réel (rendu hors-ligne,
  tests, CI) tout en gardant la même chaîne ?

## 15. Limites de cette spec

- Le gestionnaire de concurrence n'a été lu qu'en surface (règles, tris, paramètres) ; la
  logique d'éviction à la création d'un son et ses cas limites ne sont pas tous vérifiés.
  [à vérifier]
- La politique d'ordonnancement réelle du thread de rendu sur macOS (classe temps réel,
  groupe de travail) n'a pas été lue ; seule la valeur de priorité nominale l'a été. Les
  décisions d'attente du système sur CoreAudio (décalage de sécurité, latence du
  périphérique) ne sont pas dans le source lu. [à vérifier]
- Les ondes stockées en échantillons bruts (type de tampon natif) ne se décodent pas : constat
  de lecture sur la création du tampon, chemin de lecture complet non suivi. [à vérifier]
- Le comportement réel de la lecture du taux d'échantillonnage macOS est à vérifier à
  l'exécution. [à vérifier]
- Les chiffres de latence de la section 11 sont dérivés des constantes lues (1024 trames,
  2 blocs, 256 trames, 48 kHz) et du protocole de relève ; ils ne sont pas mesurés. Le
  remplissage réel de la file de sortie en régime établi doit être confirmé par un banc.
  [à vérifier]
- Les graphes sonores (cues, MetaSounds), les horloges quantifiées, AudioLink, le champ
  sonore ambisonique, la capture micro, le rendu hors-ligne et les décodeurs concrets
  (Bink, Opus, ADPCM, RAD, Vorbis) n'ont pas été lus au-delà de leurs interfaces.
- **Non lus du tout** : l'effet Doppler (et donc le calcul de la vitesse relative entre
  source et écouteur), le rôle de plusieurs écouteurs (choix de l'écouteur qui règle un son,
  partage de la réverbération, écran partagé), la spatialisation binaurale et le rendu
  ambisonique. Un design qui les vise doit d'abord les faire lire.
- Valeurs par défaut vérifiées avec leur origine : thread audio (code : inactif ;
  configuration de base : actif ; effectif hors éditeur : actif), taille de bloc et nombre
  de tampons macOS (code de la plateforme ; la configuration de base livrée les déclare
  mais la plateforme ne les lit pas), nombre de voix 32 (code ; aucune configuration livrée
  ne le surcharge), cache de flux 64 Mo (code ; la configuration de base livrée déclare la même valeur pour Windows seulement, rien pour macOS), occlusion et rayon
  asynchrone (code ; aucune surcharge de configuration livrée lue). Le moteur de mélange
  par blocs est annoncé comme le seul actif ; la configuration de base livrée porte pourtant
  un réglage d'activation du mélangeur à « faux » : aucune lecture de ce réglage n'existe
  dans le source du runtime, c'est un reste inerte.
- Le chemin de mise à jour de l'écouteur depuis la caméra et la cadence de remontée des
  résultats vers le thread de jeu n'ont pas été lus en détail. [à vérifier]
- Les dépendances vers `assets-chargement-et-streaming` (lecture de morceaux, mémoire des
  assets) et `core-taches-threads` (pool de tâches, priorités) ne sont pas répétées ici.

## 16. Actions et états pilotables

| Action ou état | Nature | Canal dans UE | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Couper le son de sortie / régler le volume principal | action, réglage | console, ligne de commande, code | oui | Le muet n'existe que hors version finale. |
| Taille de bloc, nombre de tampons en file, nombre de voix | réglage | ligne de commande, fichier de configuration, paramètres du projet | oui (partiel) | Sur macOS : taille de bloc **sans effet** (toujours 1024) ; nombre de tampons en file à 2 par défaut (code de la plateforme), la valeur 1 de la configuration livrée n'étant pas lue, seule la ligne de commande le change. |
| Activer le thread audio, le suspendre | réglage, action | configuration au démarrage, console | partiel | Le mode éditeur l'interdit. |
| Priorité et affinité du thread de rendu | réglage | console | oui | |
| Jouer un son (2D, 3D, composant) | action | script (Blueprint), code ; éditeur (aperçu) | non (aucun équivalent console général lu) | Aucune commande console générale de lecture lue ; à confirmer. [à vérifier] |
| Arrêter un son, tout arrêter, vider le périphérique | action | script, code, console partiel | partiel | |
| Pause, reprise des sons de jeu | action | état de pause du moteur | oui | Les sons d'interface sont exclus. |
| Pousser / retirer un mix de catégories, régler une catégorie | action | script, code | non | Pas d'état de mix lisible par commande lu. |
| Lister les sons actifs, voix, boucles virtualisées | lecture | statistiques à l'écran, console, Audio Insights | partiel | La liste riche est dans l'éditeur graphique. |
| Mesures de rendu (temps moyen, maxima, sous-alimentations) | lecture | console, journal, traces, statistiques CSV | oui | Le journal des temps de rendu s'active par console. |
| Solo / muet par son, sous-mix, catégorie | action | console de débogage (hors version finale), Audio Insights | partiel | |
| Désactiver filtres, effets de source, atténuation de distance, greffons, rendu parallèle | réglage de diagnostic | console | oui | Utile pour isoler un coût. |
| Désactiver l'occlusion, activer le rayon asynchrone | réglage | console | oui | |
| Virtualisation : activer/désactiver, cadence | réglage | console | oui | |
| Cache de flux : taille, vidage, journal des échecs, affichage | réglage, action, lecture | console, affichage à l'écran | partiel | |
| Voix : marges de décodage synchrone/asynchrone | réglage de diagnostic | console | oui | |
| Dump du planificateur de rendu | lecture | console (version de développement) | oui | |
| Volume, sous-mix, enregistrement de la sortie d'un sous-mix | action | script, code, éditeur | partiel | L'enregistrement est surtout exposé en script. |
| Effets de sous-mix, effets de source, réverbération par zone | réglage | éditeur (assets), script | non | Pas d'action console lue. |
| Mesure de loudness et de crête du sous-mix principal | lecture | console, Audio Insights | partiel | |
| Sélection du périphérique de sortie | réglage | éditeur (paramètres audio), ligne de commande | partiel | Inutilisable sur macOS (un seul périphérique exposé). |
| Fin de son, enveloppe, temps de lecture | événement | délégués script et code | non | Pas d'abonnement par commande. |
| Latence de bout en bout | lecture | aucune | non | Aucun relevé de latence de bout en bout n'est exposé. |

Trous à ne pas reproduire : plusieurs actions n'existent qu'en script ou en code (jouer,
mix de catégories, enregistrement), plusieurs lectures ne sont visibles que dans l'éditeur
graphique, et la latence de bout en bout n'est pas observable du tout.
