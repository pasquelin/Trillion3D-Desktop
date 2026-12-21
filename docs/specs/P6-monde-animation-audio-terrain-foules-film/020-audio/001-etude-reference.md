# Spec — Audio (du déclenchement d'un son à la carte son)

| | |
|---|---|
| **Chantier** | P6 |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-11-16 ; complétée le 2026-12-05 (écouteurs, effet Doppler, concurrence, formats et décodeurs, rendu hors temps réel, horloges quantifiées, graphes procéduraux, spatialisation, passerelle externe, macOS) ; points ouverts levés le 2026-12-18 (réverbération et intérieurs avec plusieurs écouteurs, bornes du Doppler, précision des départs quantifiés, taux d'échantillonnage macOS, valeurs par défaut de l'atténuation, du panoramique et du rééchantillonnage, écrêtage de la sortie, graphe procédural, licences, rendu hors temps réel, lecteur d'échantillons bruts, occlusion hors du thread de jeu) |
| **Modules de l'app de référence parcourus** | Engine (partie audio), AudioMixer, AudioMixerCore, AudioMixerCoreAudio, AudioMixerAudioUnit (survol, iOS), AudioExtensions, AudioPlatformConfiguration, SignalProcessing (en-têtes), Core (plateforme Apple, threads), Launch (démarrage) ; complément du 2026-12-05 : Engine (écouteurs, concurrence, précache), AudioMixer (sources générées, horloges quantifiées), SoundFields, ResonanceAudio, MicrosoftSpatialAudio et SteamAudio (existence), NonRealtimeAudioRenderer, AudioLink, l'audio procédural de l'app de référence (générateur), AudioCapture (existence), décodeurs (Opus, Vorbis, ADPCM, Bink Audio, RAD Audio, PCM) |
| **Design associé** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` |

## 1. Périmètre

Cette spec décrit la chaîne audio de l'app de référence de bout en bout : le gameplay qui
demande un son, la gestion des voix côté jeu (priorités, concurrence, virtualisation,
atténuation, occlusion), le passage des ordres vers le mélangeur, le rendu par blocs, les
bus de mixage (sous-mix), le décodage et le streaming des fichiers, et enfin le rappel du
périphérique macOS qui remet les échantillons à la carte son.

Elle suit la cible macOS d'abord. Windows et Linux ne sont cités que lorsque le
comportement diffère de façon utile. Les plateformes mobiles et consoles sont ignorées.

Hors périmètre, couvert ailleurs : le chargement d'assets en général
(`assets-chargement-et-streaming`), le système de tâches (`core-taches-threads`), la
boucle de frame (`core-boucle-de-frame`). Les graphes sonores procéduraux (cues, l'audio procédural de l'app de référence,
synthés) ne sont décrits que par leur rôle : ils produisent des « instances de lecture »
ou des flux d'échantillons que la chaîne ci-dessous consomme. Les horloges quantifiées
(Quartz), la capture micro, AudioLink, les graphes procéduraux, la spatialisation par greffon et les
formats ambisoniques ont été complétés le 2026-12-05 (flux D à F, section 15) ; la capture micro
n'est lue que par son existence.

## 2. Rôle du système

Le système audio de l'app de référence :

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

| Terme public de l'app de référence | Notion neutre | Remarque |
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
| Listener | écouteur : position et orientation de la personne qui entend, une par vue locale | Un par joueur local ; l'atténuation d'un son se calcule contre l'écouteur le plus proche |
| Doppler | décalage de hauteur dû à la vitesse relative entre source et écouteur | Pas une propriété de tout son : un nœud d'un graphe sonore |
| Sound Cue | graphe sonore ancien : nœuds (mélange, hauteur, Doppler, modulateurs) qui produisent des instances de lecture | Interprété par le thread qui met à jour les voix |
| L'audio procédural de l'app de référence | graphes sonores procéduraux compilés, rendus en continu par le mélangeur | Source « générée » : son rendu à la volée, hors fichier |
| Quartz | horloges et départs quantifiés (mesure, temps, fractions) comptés en échantillons du rendu | Description complétée en flux F |
| Spatialization plugin | greffon qui spatialise une source mono (HRTF) en stéréo | Un par appareil ; appelé par source |
| Soundfield / Ambisonics | format de champ sonore (ordre ambisonique par exemple) : encodeur par source, décodeur, convertisseur, mélangeur | Sert de format d'un sous-mix |
| AudioLink | passerelle vers un moteur audio externe : liens par sous-mix et par source, écouteurs tamponnés | Greffon modulaire |
| Source Data Override | greffon qui remplace la position apparente d'un son (propagation autour d'un angle) | Appelé par source avant les autres paramètres |
| Non-realtime renderer | plateforme de rendu hors temps réel : demande N secondes, rend à pas fixe | Pour les tests et les enregistrements |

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

### Flux D — l'écouteur, le Doppler et la sélection de l'écouteur (complément 2026-12-05)

1. **Thread de jeu, chaque frame, après le calcul de la vue.** Pour chaque vue locale (un joueur, ou plusieurs en écran partagé), le contrôleur donne la position de l'écouteur et un repère (devant, droite) ; si un casque de réalité virtuelle est actif, un décalage lié à la tête s'ajoute. Le pas de temps est passé avec la transformée ; il est nul quand la vue vient d'être coupée (changement de caméra). Cette étape ne se fait pas pour un jeu dont la fenêtre n'a pas le focus audio quand plusieurs mondes se partagent l'appareil principal.
2. **Commande vers la logique audio.** Un transfert (une commande par écouteur et par frame) copie la transformée dans la structure vue par la logique de voix. Il y calcule la **vitesse de l'écouteur** (déplacement divisé par le pas, zéro si le pas est nul) et, si l'écouteur a bougé de façon notable, force une réévaluation des boucles virtualisées.
3. **Choix de l'écouteur.** Pour chaque son, l'écouteur le plus proche (distance au carré, position de remplacement comprise : un écouteur peut déclarer une position d'atténuation différente de sa position) est choisi une fois ; il sert à l'atténuation, au panoramique, à l'occlusion, à la concurrence « plus loin » et au Doppler. Les autres écouteurs sont ignorés pour ce son : il n'y a pas de mélange du son entre écouteurs. Deux choses se règlent différemment (lecture du 2026-12-18) : (a) les **intérieurs et extérieurs de zone sonore** (volume et filtre passe-bas, fondus de 0,5 s par défaut, valeurs de repli : volume 1, filtre à sa fréquence maximale) sont gardés **par écouteur** et lus, pour un son, sur son écouteur le plus proche ; leur fondu se compte avec l'horloge du système, pas celle du jeu ; (b) la **réverbération est unique pour tout l'appareil** : à chaque mise à jour, le moteur parcourt tous les écouteurs, garde la zone sonore de plus forte priorité parmi les zones où ils se trouvent (le premier écouteur sert de base, un suivant la remplace seulement s'il est dans une zone de priorité strictement plus haute ou si la base n'avait que la réverbération par défaut), puis recopie ses réglages dans l'effet global. Un écouteur dans une zone sans réverbération propre retombe sur la réverbération par défaut du monde. Une réverbération « activée » par le jeu peut passer devant si sa priorité est plus haute.
4. **Doppler.** La vitesse de la source est calculée, pour le son actif, comme son déplacement entre deux mises à jour divisé par le pas. Un nœud Doppler d'un graphe sonore multiplie la hauteur par un facteur issu des composantes de vitesse le long de la droite source-écouteur, avec une vitesse du son figée à 330 mètres par seconde (33 000 centimètres par seconde, code), une intensité de 1 par défaut et un lissage facultatif (désactivé par défaut, vitesse d'interpolation 5). La formule est celle d'une source et d'un écouteur qui se rapprochent sur la droite qui les relie ; elle n'a **aucune borne** (une vitesse relative égale ou supérieure à celle du son donne un facteur infini ou négatif). Le facteur n'est borné que plus tard, avec toute hauteur : entre 0,4 et 2,0 (réglage du projet, valeurs du code, aucune configuration livrée ne les change). Un son sans graphe, une onde jouée seule ou une source générée n'a **pas** de Doppler automatique. Relevé du 2026-12-18 dans le moteur, le mélangeur, les extensions, le traitement du signal et les greffons livrés : un seul autre élément nommé Doppler existe, un nœud du graphe procédural qui décale la hauteur d'un signal par une ligne à retard ; il reçoit un décalage de hauteur en entrée et ne calcule **aucune vitesse** de source ni d'écouteur.

### Flux E — admission d'un son par la concurrence (complément 2026-12-05)

1. Un son porte une ou plusieurs règles de concurrence (par groupe partagé, par propriétaire, par propriétaire et par son, ou par son). Chaque règle s'évalue en son groupe ; si **une seule** règle refuse, le son est refusé ; les groupes touchés par un son accepté le reçoivent tous.
2. **Limite de redéclenchement.** Une règle peut imposer un délai minimal entre deux départs du groupe ; il se compte avec l'horloge du système, pas celle de l'audio ; le départ est enregistré dès que la règle l'autorise, **avant** l'éviction éventuelle, même si une autre règle refuse ensuite le son.
3. **Sept règles de résolution quand un groupe est plein.** Empêcher le nouveau ; arrêter le plus ancien ; arrêter le plus loin puis, à égalité, le plus ancien ou empêcher le nouveau ; arrêter le moins prioritaire (avec ou sans « puis empêcher le nouveau ») ; arrêter le plus faible. Les quatre premières décident **avant** la création du son (l'âge et la distance sont connus) ; les trois autres laissent entrer le son, et un tri en fin de frame marque les excédents à arrêter (volume ou priorité ne sont connus qu'une fois le son en marche). À égalité de volume, les sons récents sont arrêtés d'abord, pour éviter les boucles qui alternent entre virtuelle et réelle.
4. **Éviction.** Le son évincé est retiré du groupe tout de suite (il ne compte pas pour les sons suivants de la même frame), puis reçoit un fondu de sortie avant l'arrêt.
5. **Atténuation par génération.** Un groupe peut baisser le volume des sons plus anciens à chaque nouvel arrivant (volume à la puissance du nombre de générations d'écart), avec un temps d'attaque et un temps de relâchement.

### Flux F — départ quantifié, rendu hors temps réel, passerelle externe (complément 2026-12-05)

- **Horloges quantifiées.** Chaque horloge a un tempo et une mesure ; elle avance par le **thread de rendu**, par blocs d'échantillons (compteur de trames avant l'événement). Une commande quantifiée (jouer un son, pause, etc.) se place sur une limite : mesure, temps, fractions de note (1/32 à entière), pointées, triolets, « tick » (la plus petite), ou immédiat. Elle s'exécute dans le bloc où la limite tombe, et **à l'échantillon près dans ce bloc** (lecture du 2026-12-18) : l'horloge calcule le nombre de trames restant avant la limite (arrondi à l'entier), et, pour un départ de son, ce nombre devient un retard en trames appliqué à la source dans le bloc. Le son doit déjà être prêt : la commande prévient le jeu 40 ms à l'avance (valeur du code, par horloge) pour qu'il lance et prépare le son en pause ; une limite plus proche que 40 ms laisse un son mal préparé, donc en retard. Un changement de tempo ou une remise à zéro placé sur une limite recale aussi les commandes en attente à l'échantillon près. L'état (position, tempo) est copié pour le thread de jeu à chaque mise à jour. Les accès de l'horloge se protègent par un verrou, pris aussi par le thread de rendu. Quand le mélangeur ne tourne pas, une variante « basse résolution » fait avancer l'horloge depuis le thread de jeu, par le temps écoulé, sans précision d'échantillon.
- **Rendu hors temps réel.** Une plateforme de sortie particulière ne passe pas par un périphérique : on lui demande de rendre un nombre de secondes, elle avance à pas fixe (pas de fondu de sortie ni d'attente matérielle) ; les files de commandes sont vidées de façon synchrone. Le même mélangeur sert.
- **Sources générées.** Les sons produits par un graphe procédural, un synthétiseur ou un bus sont des sources d'une plage d'identifiants distincte des ondes. Chacune est interrogée par blocs : l'appel de rendu boucle jusqu'à remplir le tampon ; une réponse vide sans fin déclarée est un silence journalisé. Le graphe procédural se construit par une tâche asynchrone ; **tant qu'il n'est pas construit, la source rend du silence** (un compteur de rendus manqués existe) ; un cache d'opérateurs déjà construits permet de les préparer à l'avance. Il rapporte un coût relatif de rendu (atomique, au minimum 1) lu par le reste du système. Sa cadence interne est de **100 blocs par seconde** par défaut (code) à 48 kHz, soit environ 480 trames par bloc ; la cadence et le taux d'échantillonnage se règlent par niveau de qualité du projet, par plateforme, et par asset. Le nombre de trames par bloc est arrondi à l'alignement SIMD, entre ce minimum et 16 384. Si un bloc interne produit plus que l'appelant ne demande, le surplus est gardé dans un tampon de débordement. Le catalogue de nœuds standard compte une soixantaine de familles : oscillateurs et synthèse additive, filtres, enveloppes, retard, réverbération à plaques, compresseur et limiteur, panoramique stéréo et à différence de temps entre les oreilles, bruits, déclencheurs, mathématiques, écriture de fichier d'onde.
- **Spatialisation par greffon.** Un greffon reçoit la source mono et sa transformée, rend en stéréo ; un indicateur dit si le greffon est un envoi externe. Un autre greffon peut remplacer la position apparente du son (propagation). Un champ sonore (par exemple ambisonique) a un encodeur (sources avec leurs positions), un décodeur (vers les haut-parleurs), un convertisseur et un mélangeur ; les encodages identiques envoyés à plusieurs sous-mix ne sont faits qu'une fois (identifiant des réglages).
- **Passerelle externe.** Des fabriques créent des liens par sous-mix et par source ; des écouteurs tamponnés copient les échantillons par blocs et signalent la fin du flux ; une plateforme de sortie dédiée fait tourner le mélangeur au rythme du moteur externe (lecture du 2026-12-18) : le début et la fin de chaque rendu viennent d'un synchroniseur externe, qui fixe aussi le taux d'échantillonnage et le nombre de canaux ; un thread de sortie « nul » tient le mélangeur ouvert sans périphérique.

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
ordinaire, **pas** une classe temps réel : le code ne demande ni politique d'ordonnancement
temps réel ni groupe de travail audio, lecture confirmée le 2026-12-18 ; ce que le système en
fait à l'exécution n'est pas dans le source). Il boucle : remplir le tampon circulaire tant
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
  plateformes ; chaque lecture d'un son court **compressé** redécode. Un son stocké en échantillons bruts n'a rien à décompresser : il passe par un lecteur d'échantillons bruts, enregistré avec celui de l'ADPCM (variante « hybride » par défaut, valeur du code ; l'ancienne se choisit par réglage de diagnostic). Lecture du 2026-12-18 : ce lecteur **copie** les octets du morceau vers le tampon entier 16 bits de la tâche de décodage, puis la même conversion en flottant s'applique ; il n'y a **pas** de lecture directe d'un tampon flottant résident. Un son brut coûte donc une copie et une conversion par bloc, jamais un décodage, mais il reste dans le chemin de blocs, de tâches et de tampons des sons compressés.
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
  jeu : le code appelle directement la requête de rayon du monde depuis cette chaîne, et un
  commentaire du code reconnaît « une course très étroite » si le monde devient invalide avant le
  verrou de scène (lecture du 2026-12-18). Le premier test d'un son est toujours synchrone, même
  quand la variante asynchrone est choisie. Cette variante fait aller-retour par le thread de jeu et le
  moteur de requêtes de scène, avec un pointeur brut vers le son actif gardé dans une table jusqu'au
  retour ; l'intervalle entre deux tests se compte sur le temps de lecture propre du son, pas sur l'horloge du jeu. Le résultat n'est qu'un booléen interpolé (filtre passe-bas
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
- **CL-9 — Taux d'échantillonnage.** Le mélangeur tourne à 48 kHz (valeur du code ; sur macOS,
  le taux annoncé est celui du flux, 48 kHz par défaut). La requête « taux du périphérique » réutilise
  l'adresse de propriété « périphérique de sortie par défaut », dont la valeur est un
  identifiant de 4 octets, et l'écrit dans un nombre de 8 octets déjà fixé à 48 000 : sur les
  processeurs actuels, seuls les bits de poids faible changent, le taux reste 48 000 à un milliardième
  près. **Le taux réel du matériel n'est donc jamais lu** (déduction de lecture, sur machine à octets
  de poids faible en premier). Un périphérique à 44,1 ou 96 kHz est servi par la conversion de
  l'unité de sortie du système, hors du moteur ; sa qualité n'est pas dans le source.
- **CL-10 — Virtualisation.** Seules les boucles sont virtualisées. Un son court inaudible à
  la demande est rejeté ; un son court devenu inaudible en cours de lecture est simplement
  arrêté ou joué sans effet. Les boucles virtualisées sont réévaluées à une cadence de 0,1 s
  à 3 s selon leur distance.
- **CL-11 — Voix saturées.** Quand toutes les voix sont prises, l'arrêt avec fondu d'une voix
  la garde occupée environ 10 ms ; si une source est demandée entre-temps, la plus ancienne
  voix en arrêt est coupée net (clic possible).
- **CL-12 — Ordre de tri non stable.** Le tri des instances par priorité n'est pas stable ;
  deux sons de priorité équivalente peuvent permuter d'une frame à l'autre. Dans les groupes
  de concurrence, le comparateur du tri de fin de frame répond toujours « vrai » pour les quatre
  règles qui évincent avant la création du son. Lecture du 2026-12-18 : ce tri n'est atteint que si
  un groupe contient plus de sons que son maximum (par exemple après une baisse du maximum en
  cours de jeu), cas que l'éviction à la création empêche en usage normal ; l'ordre est alors
  indéfini et les sons à arrêter sont choisis au hasard du tri. Défaut d'exactitude latent, sans effet courant.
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

- **CL-17 — Doppler d'une source téléportée.** La vitesse d'une source se déduit de son déplacement depuis la dernière mise à jour ; une source déplacée d'un coup (téléportation, changement de scène) a une vitesse énorme pendant une mise à jour, donc un facteur de hauteur extrême, que seule la borne générale de hauteur coupe ensuite (0,4 à 2,0 ; valeurs du code et du réglage du projet, aucune configuration livrée ne les change) : le son saute donc à l'octave supérieure pendant une mise à jour. Le premier calcul de vitesse d'un son part de l'**origine du monde**, pas de la position de départ du son (la dernière position retenue vaut zéro à la création) : un son créé loin de l'origine a, à sa première mise à jour, une vitesse de plusieurs kilomètres par seconde. Pour l'écouteur, un pas nul (coupure de caméra) annule la vitesse ; pour une source, rien d'équivalent n'existe. Une vitesse relative égale ou supérieure à celle du son donne un facteur négatif ou infini avant la borne : la hauteur colle alors à la borne basse.
- **CL-18 — Plusieurs écouteurs.** Un son n'est calculé que pour l'écouteur le plus proche, y compris pour les intérieurs de zone et l'atténuation (la réverbération, elle, est unique : zone de plus forte priorité parmi tous les écouteurs) ; en écran partagé, un joueur n'entend pas ce que l'autre entend de près selon sa propre position : il y a une seule sortie mélangée.
- **CL-19 — Éviction par le tri.** Trois règles de concurrence sur sept n'agissent qu'après la création du son : le son démarre (allocation, début de décodage), puis une frame plus tard il est arrêté ; avec des sons très fréquents, du travail est perdu.
- **CL-20 — Redéclenchement mesuré sur l'horloge du système.** Le délai minimal entre deux sons d'un groupe ne tient compte ni de la pause du jeu ni de la dilatation du temps ; un groupe refusé par une autre règle a quand même enregistré le départ.
- **CL-21 — Source générée qui ne rend rien.** Une source générée qui rend zéro échantillon sans se déclarer finie produit un silence et un avertissement de développement, sans fin de son.
- **CL-22 — Précache par défaut.** Par défaut une onde compressée n'est pas décompressée en mémoire ; elle est décodée par blocs à la lecture, avec quelques blocs précalculés au premier départ ; la décompression complète en PCM ne se fait que sur demande explicite (code). Une onde marquée « diffusée en flux » passe par le cache de flux quand la plateforme le permet.
- **CL-23 — macOS : changement de périphérique et taux d'échantillonnage.** Les deux points d'entrée prévus pour détecter un changement de périphérique et déplacer le flux vers un autre sont vides (marqués à faire, ils répondent « non »). Le flux utilise l'unité de sortie par défaut du système, qui peut suivre le périphérique par défaut d'elle-même `[à vérifier : comportement du système, absent du source ; une seule observation à l'exécution le tranche]`. Pour le taux d'échantillonnage, voir CL-9 (jamais lu, 48 kHz fixe). Le tampon matériel de 256 trames n'est posé que sur le périphérique par défaut présent au démarrage : un périphérique branché ensuite garde son réglage propre. La sortie est toujours stéréo.
- **CL-24 — Priorité du thread de rendu sur macOS.** Le thread de rendu reçoit la priorité nominale « la plus haute » et, sur plateforme Apple, un niveau 45 de priorité sur l'échelle du système, en gardant la politique d'ordonnancement qu'il avait ; aucune classe temps réel ni groupe de travail audio n'est demandé (code). Le rappel du périphérique, lui, est sur le thread temps réel du système.

## 10. Coûts observés

Constats de lecture, aucune mesure.

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| Évaluation de la concurrence à la création d'un son (groupes, évictions) et tri par groupe plein en fin de frame | travail (thread de jeu ou logique audio) | À chaque demande de son, chaque frame | Sons d'un groupe × groupes par son |
| Mise à jour de l'écouteur : une commande par écouteur et par frame, vitesse calculée | allocation (fermeture), travail | Chaque frame | Nombre d'écouteurs |
| Rendu d'une source générée (graphe procédural) par blocs, avec coût relatif | travail | Chaque bloc, chaque source générée | Taille du graphe × sources |
| Horloge quantifiée : tick par bloc, verrou partagé avec le jeu | verrou, travail | Chaque bloc, chaque horloge | Horloges, commandes en attente |
| Spatialisation par greffon (HRTF) par source | travail (thread de rendu) | Chaque bloc, chaque source spatialisée | Sources |
| Décodage en temps réel par format (Vorbis, Opus, ADPCM, Bink, RAD) | travail (pool de tâches) | Chaque bloc décodé | Voix compressées |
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
| Redécodage à chaque lecture d'un son court compressé (pas de cache PCM ; les sons bruts ont un lecteur dédié qui copie les blocs puis les convertit) | travail refait | Chaque lecture | Taux de déclenchement |
| Attente du thread de rendu sur le décodage | verrou, attente | Au changement de bloc d'une voix | Voix, charge du pool |
| Verrou unique du cache de flux | verrou | À chaque accès de morceau par un décodeur | Voix en flux |
| Sous-mix en série | thread | Chaque bloc | Profondeur de l'arbre, effets |
| Thread de rendu réveillé sans son | thread, tâche | Chaque bloc, toujours | Fixe (≈ 47 par seconde) |
| Précache synchrone en dernier recours | I/O et CPU sur le thread appelant | Premier usage d'une onde non prête | Taille de l'onde |
| Rééchantillonnage linéaire par source, y compris la conversion de taux des fichiers qui ne sont pas à 48 kHz | travail, qualité | Chaque bloc, chaque voix dont la hauteur ou le taux diffère | Voix |
| Rayon d'occlusion appelé depuis la chaîne audio, avec course étroite documentée | travail, contact avec le monde | Toutes les 0,1 s par son occluable | Sons occluables |
| Remise à zéro d'un tampon de 8 Ko à chaque dépilage, dans le rappel du périphérique | travail inutile, dans le thread le plus sensible | Chaque rappel (256 trames) | Fixe |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `AUD-F1` | Latence de bout en bout structurellement longue et cadencée par blocs | Mise à jour audio une fois par frame ; double tampon de commandes relevé au plus une fois par bloc ; bloc de rendu de 1024 trames ; file de sortie de 2 blocs ; tampon matériel de 256 trames | Des bornes sommées : au moins environ 43 ms entre le calcul d'un bloc et son écoute, plus jusqu'à environ 21 ms d'attente de la relève, plus jusqu'à une frame de jeu avant la relève, plus un nombre de frames d'attente de préparation du fichier. Le minimum ne diminue pas quand le CPU est plus rapide (valeurs dérivées des constantes lues, non mesurées) | D15 | haute |
| `AUD-F2` | Réglages de latence ignorés sur macOS | Taille de bloc codée en dur à 1024 ; nombre de tampons à 2 par défaut (la configuration de base livrée en déclare 1 mais la plateforme ne la lit pas ; seule la ligne de commande le change) ; tampon matériel imposé au périphérique système | Le projet ne peut pas réduire la taille de bloc par réglage ; il ne peut changer le nombre de tampons que par la ligne de commande ; changer le tampon du périphérique affecte les autres applications | D15 | haute |
| `AUD-F3` | Le rendu audio dépend du pool de tâches du jeu | Le thread de rendu lance des tâches de haute priorité sur le pool partagé et attend ; le code documente un interblocage avec les workers | Un pic de charge du jeu retarde le rendu audio, risque d'interblocage, inversion de priorité | D2 | haute |
| `AUD-F4` | Le décodage peut bloquer le mélange entier | Le thread de rendu attend la fin de la tâche de décodage d'une voix au changement de bloc ; la tâche part sur le pool général ou d'arrière-plan | Une seule voix en retard fait manquer le bloc pour toutes les autres : trou global | D13 | haute |
| `AUD-F5` | La logique de voix tourne dans la frame de jeu dans l'éditeur, et reste liée à la frame dans un jeu | Dans le code, le thread audio est inactif par défaut ; la configuration de base livrée l'active, et le démarrage la lit hors éditeur : valeur effective **active dans un jeu, inactive dans l'éditeur**. Ce « thread » est une chaîne de tâches sérialisée sur le pool partagé, à priorité normale ; la mise à jour est appelée en fin de frame et le thread de jeu attend la fin de la précédente (synchronisation active par défaut) ; occlusion synchrone ; chaîne suspendue pendant la collecte | Dans l'éditeur, le coût audio s'ajoute à la frame et croît avec les sons : la gêne y est forte (haute pour l'éditeur) ; la gravité retenue est celle d'un jeu livré. Dans un jeu, le coût quitte le thread de jeu mais reste cadencé par la frame et dépendant du pool partagé (voir AUD-F3) : une frame longue retarde la logique de voix, la collecte la suspend | D2 | moyenne |
| `AUD-F6` | Allocations sur le chemin chaud | Un son actif et ses instances par demande, une fermeture par paramètre et par voix, une tâche et un tampon par bloc décodé, copies de tableaux par frame, tâches lancées par bloc | Pression d'allocation proportionnelle au nombre de sons et de frames ; contention possible d'allocateur sur le thread de rendu | D4 | haute |
| `AUD-F7` | Redécodage permanent des sons courts compressés | Le cache PCM est désactivé pour toutes les plateformes ; toute onde compressée est décodée à chaque lecture (les ondes stockées en échantillons bruts ont leur propre lecteur, enregistré avec celui de l'ADPCM, et le même chemin de blocs : ils sont recopiés par blocs puis convertis, jamais lus directement) | CPU et allocations répétés pour les effets compressés très fréquents ; le contournement (stocker brut) coûte de la mémoire et du disque | D4 | moyenne |
| `AUD-F8` | Coût fixe quand rien ne joue | Flux ouvert en permanence, thread de rendu qui lance une tâche à chaque bloc, mise à jour audio par frame même sans son | Réveils continus à environ 47 Hz et travail par frame sans effet | D16 | moyenne |
| `AUD-F9` | Rappel temps réel non strictement temps réel | Le rappel prend un verrou en essai, remet à zéro un tampon de 8 Ko, signale un événement (appel système), peut journaliser | Risque de gigue ou d'inversion dans le thread le plus sensible ; priorité de rendu non temps réel | D15 | moyenne |
| `AUD-F10` | Support macOS incomplet | Aucun changement de périphérique, stéréo seulement, un seul périphérique, lecture du taux sans effet (48 kHz fixe, voir CL-9) | Casque ou interface branché en cours de jeu : comportement non géré ; pas de multicanal | hors liste | haute |
| `AUD-F11` | Virtualisation partielle | Virtualisation limitée aux boucles ; un son court inaudible est rejeté ou arrêté | Perte de sons brefs et d'état ; comportement différent entre boucle et ponctuel | hors liste | moyenne |
| `AUD-F12` | Couplage fort aux objets assets et à leur collecte | Les décodeurs, tampons et listes de références dépendent des objets onde ; le thread audio est suspendu pendant la collecte ; retour au jeu par identifiants | Cycles de vie fragiles, attentes sur la collecte, impossibilité d'isoler le rendu | D1 | moyenne |
| `AUD-F13` | Occlusion rudimentaire et mal placée | Un seul rayon par son, synchrone par défaut, résultat booléen ; occlusion désactivée par défaut | Pas de diffraction ni de transmission ; coût sur le thread de jeu ; changements perçus par à-coups interpolés | hors liste | moyenne |
| `AUD-F14` | Famine de flux traitée par du silence | Morceau absent du cache : zéros dans le flux, relèvement de priorité de lecture | Trous audibles ; verrou global du cache contesté par tous les décodeurs | D13 | moyenne |
| `AUD-F15` | Départ non précis à l'échantillon et temps de mix cadencés par bloc | Les commandes s'appliquent au début d'un bloc ; l'horloge audio avance par bloc | Granularité de 21 ms sur les départs et les fondus de mix | D15 | basse |
| `AUD-F16` | Tri instable et seuil de commandes binaire | Tri non stable des voix, division entière sur le remplissage de file | Permutations de voix de même priorité, comportement de régulation inattendu | hors liste | basse |
| `AUD-F17` | Le Doppler n'est pas une propriété du son mais un nœud de graphe sonore ; la vitesse du son est écrite en dur (330 m/s) ; le lissage est désactivé par défaut | Calcul dans un nœud ; constante dans le code | Les sons joués sans graphe n'ont pas de Doppler ; la vitesse du son ne se règle pas ; un saut de position donne un à-coup de hauteur | hors liste | moyenne |
| `AUD-F18` | Un son n'est calculé que pour l'écouteur le plus proche | Choix d'un écouteur unique par son pour l'atténuation, le panoramique, l'occlusion et le Doppler ; une seule sortie mélangée | En écran partagé, le même son n'est pas rendu pour chaque joueur ; la réverbération n'est pas par écouteur | hors liste | moyenne |
| `AUD-F19` | La décision d'admission d'un son n'est pas atomique : le délai de redéclenchement s'inscrit avant l'éviction, et un groupe refusé par une autre règle a déjà enregistré le départ ; trois règles sur sept ne peuvent juger qu'après la création du son | Évaluation groupe par groupe avec horloge du système ; tri différé | Sons refusés qui bloquent les suivants ; sons créés puis arrêtés ; travail perdu pour des sons fréquents | hors liste | moyenne |
| `AUD-F20` | Les horloges quantifiées prennent un verrou qui est aussi pris par le jeu, sur le thread de rendu à chaque bloc | Section critique autour de la liste d'horloges, appelée depuis le rendu et depuis le jeu | Un jeu qui manipule les horloges peut retarder un bloc de rendu | D15 | moyenne |
| `AUD-F21` | Cinq formats et décodeurs coexistent, dont deux (Bink Audio, RAD Audio) sont des bibliothèques précompilées de l'éditeur de l'app de référence, sous sa licence propre et non sous une licence ouverte (lecture des fichiers de construction et des en-têtes, 2026-12-18) ; les décodeurs Opus et Vorbis viennent de bibliothèques tierces ouvertes ; le format par plateforme change (macOS : Vorbis ; base : Bink Audio) | Décodeurs enregistrés par modules ; défauts de plateforme par fichier de configuration | Des dépendances incompatibles avec une liste blanche de licences ; contenus à recompresser par plateforme | hors liste | basse |
| `AUD-F22` | Sur macOS, la détection de changement de périphérique et le déplacement du flux sont des points d'entrée vides, la requête du taux réutilise une adresse de propriété sans la changer, la sortie est stéréo | Plateforme minimale | Voir AUD-F10 : le défaut est maintenant constaté dans le code, pas supposé | hors liste | haute |
| `AUD-F23` | Les réglages par défaut du son spatial sont les moins réalistes | Loi de distance **linéaire** par défaut (le volume baisse en droite jusqu'à zéro à 36 m du rayon intérieur de 4 m ; code), au lieu de la loi inverse de la distance ; modèle « naturel » seulement sur demande, avec une baisse linéaire en décibels (60 dB au maximum) ; panoramique **linéaire** par défaut (somme des amplitudes constante : au milieu chaque côté est à −6 dB, soit un creux de 3 dB en puissance ; la loi à puissance constante existe en réglage) et montée d'un son mono en stéréo à 0,5 par côté (−6 dB ; réglages du projet, valeurs du code, aucune configuration livrée ne les change) ; filtre d'absorption de l'air, occlusion et envoi de réverbération réglés par profil (absorption éteinte, occlusion éteinte, envoi de réverbération allumé) | Un son lointain disparaît trop vite puis coupe net ; un son qui passe devant l'écouteur dans un sens de panoramique perd de l'énergie au centre ; le jeu livré sonne plat tant que chaque profil n'est pas réglé à la main | hors liste | moyenne |
| `AUD-F24` | Le rééchantillonnage de la hauteur et des taux est une interpolation linéaire sans filtre | Chaque source qui joue à une hauteur différente de 1 passe par un interpolateur linéaire (rapport entre 0,01 et 100) ; la conversion d'un fichier à 44,1 kHz vers le mélangeur à 48 kHz emploie le même chemin ; le rapport est lissé sur le bloc | Repliement de spectre et perte d'aigus audibles, surtout pour une hauteur qui monte (Doppler, variations de vitesse) ou pour les fichiers à 44,1 kHz | hors liste | moyenne |
| `AUD-F25` | Écrêtage dur de la sortie, sans limiteur dans le code | Le mélange final est borné entre −1 et 1 par un écrêtage brut (une marge de −6 dB par plateforme existe, appliquée à chaque source avant le mélange, pas sur le total) ; un limiteur avec anticipation existe parmi les effets de sous-mix, mais sa présence dans la chaîne principale dépend d'un asset de contenu non lu | Beaucoup de voix fortes superposées donnent une distorsion numérique et des craquements ; la marge de −6 dB baisse le niveau de toutes les sources pour rien quand peu de voix jouent | hors liste | moyenne |
| `AUD-F26` | Le Doppler n'a aucune borne propre et part de l'origine du monde | Facteur sans borne, vitesse initiale calculée depuis la position zéro, aucune réinitialisation à la téléportation | Octave brusque à la création d'un son loin de l'origine, ou à chaque saut de position ; hauteur collée à 0,4 ou 2,0 près de la vitesse du son | hors liste | moyenne |
| `AUD-F27` | Zones sonores : fondus sur l'horloge du système, réverbération unique par appareil | Les fondus d'intérieur et d'extérieur se comptent sur l'horloge du système ; la réverbération suit la zone de plus forte priorité parmi tous les écouteurs | Les fondus ne suivent ni la pause ni la dilatation du temps ; en écran partagé, un joueur entend la réverbération de la zone de l'autre | hors liste | basse |
| `AUD-F28` | Le rendu hors temps réel écrit en 16 bits et annonce une durée fixe | Le fichier est écrit en entiers 16 bits ; l'en-tête déclare 5 secondes (le code l'indique comme « piège » connu) ; le mode se choisit par un paramètre de ligne de commande ; rendu par blocs de 256 trames par défaut | Perte de précision pour un rendu de cinéma ; en-tête à corriger après coup ; pas de pistes multiples | hors liste | basse |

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

- **Le Doppler dans un nœud de graphe**, avec une vitesse du son figée : une propriété d'un son devient une brique d'un graphe.
- **Un écouteur unique par son** : simple, mais incompatible avec l'écran partagé.
- **Un délai de redéclenchement sur l'horloge du système**, posé avant la décision finale.
- **Des règles de concurrence dont la moitié ne juge qu'après la création du son.**
- **Les horloges quantifiées protégées par un verrou** pris par le thread de rendu.
- **Des changements de périphérique non gérés par le moteur** sur macOS.
- **Une loi de distance linéaire et un panoramique linéaire comme défauts** : ils économisent du calcul, au prix d'un son peu naturel.
- **Une interpolation linéaire pour toute hauteur et tout taux** : simple et rapide, mais sans filtre contre le repliement.
- **Un écrêtage brut en sortie** plutôt qu'un limiteur sur le total.
- **Un taux d'échantillonnage fixé à 48 kHz et converti par le système** : le moteur ne connaît pas le matériel qu'il sert.
- **Une vitesse de source déduite de la position précédente, avec zéro comme première position** : un état d'initialisation sans sens physique.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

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

- **Des horloges quantifiées** (tempo, mesure, fractions, pointées, triolets) qui font démarrer des sons sur la musique, avec état disponible pour le jeu.
- **Des sources générées** (graphe procédural, synthétiseur, bus) au même niveau que les ondes, avec un coût relatif lisible.
- **Une architecture d'extensions de spatialisation** par source, de remplacement de position et de champs sonores (encodeur, décodeur, convertisseur, mélangeur, déduplication des encodages), et un plugin ambisonique binaural de qualité réglable.
- **Un rendu hors temps réel** qui réutilise le mélangeur à pas fixe.
- **Une passerelle externe** qui laisse un moteur audio tiers entendre les sous-mix et les sources.
- **Un départ quantifié précis à l'échantillon dans le bloc**, avec une préparation 40 ms à l'avance qui laisse au jeu le temps de lancer le son : la barre à dépasser pour la musique interactive.
- **Des fondus d'intérieur et d'extérieur de zone**, par écouteur, avec volume et filtre distincts : une ergonomie claire pour les ambiances.
- **Une marge de niveau par plateforme** (−6 dB déclaré pour macOS) pour harmoniser le volume entre appareils.
- **Des règles de concurrence variées** : sept règles de résolution, quatre portées (groupe, propriétaire, propriétaire par son, son), atténuation par génération.
- **Un lecteur de fichiers par format** enregistré (cinq formats dont les échantillons bruts), des défauts de plateforme et un précache qui choisit le décodage résident ou en flux.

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
- **EX-18** — Plusieurs écouteurs locaux sont pris en charge : chaque son est rendu pour l'écouteur voulu (ou pour chacun) avec sa réverbération, sans mélange arbitraire ; le choix est documenté.
- **EX-19** — Le Doppler est une propriété de toute source spatialisée, avec une vitesse du son réglable, un lissage par défaut et une vitesse de source qui ignore les sauts de position ; il se règle par catégorie.
- **EX-20** — La décision d'admission d'un son est atomique : rien n'est écrit si le son est refusé ; les délais de redéclenchement suivent l'horloge du jeu (pause et dilatation comprises) ; les règles dont le jugement demande le volume ou la priorité sont évaluées avant la création quand les valeurs sont prévisibles.
- **EX-21** — Les horloges quantifiées n'ont aucun verrou sur le thread de rendu ; leurs départs sont précis à l'échantillon, mesurés par un banc ; leur état est lisible par le jeu sans verrou.
- **EX-22** — Les sources générées sont comptées dans le budget de rendu comme les voix ; une source qui ne rend rien le signale ; aucun silence muet.
- **EX-23** — Le moteur offre une spatialisation binaurale de base sous licence permissive et un point d'extension pour un champ sonore ; l'ordre ambisonique est un réglage.
- **EX-24** — Un rendu hors temps réel est disponible avec la même chaîne, déterministe et à pas fixe (reprise de Q-12).
- **EX-25** — Les décodeurs sont sous licences admises ; la décision « résident ou en flux » est un réglage par asset avec un budget de mémoire ; les ondes en échantillons bruts passent par la même chaîne de blocs.
- **EX-26** — Sur macOS, le taux d'échantillonnage et le nombre de canaux sont lus correctement au démarrage et à chaque changement de périphérique ; le multicanal est possible.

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
- **Q-13** — En écran partagé ou à plusieurs écouteurs, rend-on le mix pour chaque écouteur (plusieurs sorties) ou un mélange commun ? Quelle réverbération par écouteur ?
- **Q-14** — Le Doppler est-il actif par défaut sur toute source en mouvement ? Quelle vitesse du son, quel lissage, quelle borne de hauteur ?
- **Q-15** — Qui possède l'horloge quantifiée (rendu ou jeu) et quelle précision de départ promet-on (échantillon, bloc) ?
- **Q-16** — Quelle spatialisation par défaut : panoramique par azimut, HRTF intégré, ambisonique ? Que laisse-t-on aux greffons ?
- **Q-17** — Quel format de graphe sonore procédural, et sous quel budget de rendu et de mémoire ?
- **Q-18** — Une passerelle vers un moteur audio externe est-elle utile, et pour qui (outils de studio, middleware) ?
- **Q-19** — Quels formats de fichier et quels décodeurs, avec quelles licences, et quelle politique résident / en flux par asset ?
- **Q-20** — Quelle loi de distance par défaut pour un son spatial : décroissance linéaire (comme l'app de référence), inverse de la distance (physique), ou courbe naturelle en décibels ? Quel rayon de départ et quelle portée ?
- **Q-21** — Quel panoramique et quelle montée mono-stéréo par défaut : à amplitude constante (creux au centre) ou à puissance constante ?
- **Q-22** — La sortie principale porte-t-elle par défaut un limiteur (avec anticipation) plutôt qu'un écrêtage brut ? Où placer la marge de niveau par plateforme : sur chaque source ou sur le total ?
- **Q-23** — Le mélangeur tourne-t-il à un taux fixe (48 kHz) converti par le système, ou au taux réel du périphérique lu au démarrage et à chaque changement ? Quelle qualité de rééchantillonnage pour la hauteur et pour les fichiers à un autre taux ?
- **Q-24** — La vitesse d'une source (Doppler, effets liés au mouvement) ignore-t-elle les sauts de position et la première mise à jour ? Qui en est propriétaire (l'audio ou la scène) ?

### Statut des questions au 2026-12-18

Tranchées par une décision : **Q-1** (rendu dans le rappel du périphérique, travail lourd en fond : DEC-185) ; **Q-2** (la taille de bloc est une règle lue au matériel, jamais un nombre : DEC-105 ; un mode repos peut l'agrandir : DEC-187 ; la valeur se confirme par banc) ; **Q-6** (le mixage est une donnée de projet : DEC-186 ; sa modification en jeu reste à concevoir) ; **Q-7** et **Q-16** (binaural intégré sous licence permissive, ambisonique en option, objets de plateforme par l'interface du système : DEC-297, DEC-187) ; **Q-10** (commandes datées à l'échantillon : DEC-185) ; **Q-13** (le jeu choisit entre un mélange par joueur et un mélange commun : DEC-297) ; **Q-15** (l'horloge du périphérique fait foi, départs datés à l'échantillon : DEC-185) ; **Q-17** (outil de graphe sonore à nous, dans l'éditeur : DEC-186 ; budget de rendu encore ouvert) ; **Q-18** (aucun pont vers un moteur audio tiers : DEC-186) ; **Q-19** en partie (décodeurs en Rust sûr, jamais la bibliothèque refusée : DEC-187 ; politique résident ou en flux encore ouverte, voir Q-5).

Restent ouvertes : Q-3, Q-4, Q-5, Q-8, Q-9, Q-11, Q-12, Q-14, Q-20 à Q-24. Les questions Q-3, Q-4, Q-8 et Q-11 sont techniques : elles se tranchent par un banc, avec leur défaut écrit au design (DEC-223).

### Exigences ajoutées le 2026-12-18

- **EX-27** — Le mélangeur lit le taux et le nombre de canaux réels du périphérique et tient compte de leur changement ; aucun taux n'est supposé (DEC-105, DEC-148).
- **EX-28** — Le rééchantillonnage (hauteur, taux de fichier) filtre contre le repliement de spectre ; sa qualité est un réglage mesuré en écoute et en coût.
- **EX-29** — La sortie principale n'écrête pas en dur : une limitation douce et mesurable protège le total ; le niveau de marge de plateforme ne baisse pas les sources quand peu de voix jouent.
- **EX-30** — Les valeurs par défaut du son spatial (distance, panoramique, absorption de l'air, réverbération) donnent un son plausible sans réglage de profil ; la loi de distance par défaut décroît comme la physique.
- **EX-31** — La vitesse d'une source part de sa position de création, ignore les sauts (téléportation, changement de scène) et sert à tout effet lié au mouvement ; toute hauteur résultante est bornée par un réglage lisible.
- **EX-32** — Les fondus de zones sonores suivent l'horloge du jeu (pause et dilatation du temps comprises) ; la réverbération est calculée par écouteur quand le jeu choisit un mélange par joueur.
- **EX-33** — Un départ quantifié garde la précision d'échantillon lue dans l'app de référence (retard en trames dans le bloc) et la prolonge aux commandes datées de DEC-185 ; la préparation à l'avance d'un son est un réglage par horloge, lisible.

## 15. Limites de cette spec

Lu en première lecture (2026-11-16) : chaîne complète du jeu au rappel du périphérique macOS (flux A à C), gestion des voix côté jeu (priorités, virtualisation, atténuation, occlusion), commandes vers le mélangeur, rendu par blocs, sous-mix, décodage et flux, cache de flux, rappel de CoreAudio.

Lu le 2026-12-05 (complément) :

- **Écouteurs et Doppler** : mise à jour de l'écouteur depuis la vue de chaque joueur local, transfert vers la logique de voix, vitesse de l'écouteur, choix de l'écouteur le plus proche, vitesse des sources, nœud Doppler.
- **Concurrence** : évaluation d'admission (quatre portées, sept règles de résolution, refus par une seule règle, délai de redéclenchement, éviction immédiate pour quatre règles, tri différé pour les trois autres, atténuation par génération, fondu d'arrêt).
- **Rendu sur macOS** : création du thread de rendu (priorité nominale la plus haute, niveau 45 de l'échelle d'Apple), points d'entrée de la plateforme CoreAudio, tampon de 1024 trames.
- **Ondes et décodeurs** : choix du type de décodage au précache, cinq formats enregistrés plus les échantillons bruts ; formats de plateforme (Vorbis pour macOS, Bink Audio pour la base).
- **Horloges quantifiées**, **rendu hors temps réel**, **sources générées**, **spatialisation par greffon et champs sonores**, **passerelle externe**, **capture du micro** (existence seulement).

Levé le 2026-12-18 (lecture du source, chaque point corrigé dans le texte) :

| Point ouvert | Résultat |
|---|---|
| Réverbération et intérieurs avec plusieurs écouteurs | Intérieurs par écouteur (flux D, point 3) ; réverbération unique, zone de plus forte priorité parmi tous les écouteurs. |
| Doppler hors du nœud : sources générées, graphe procédural, greffons | Aucun calcul de vitesse ailleurs ; un nœud de graphe décale la hauteur sans vitesse. Borne générale de hauteur 0,4 à 2,0 (flux D, CL-17). |
| Précision d'un départ quantifié dans un bloc | À l'échantillon près, par un retard en trames dans le bloc ; préparation 40 ms avant (flux F). |
| Graphe procédural : cadence, cache, nœuds | 100 blocs par seconde à 48 kHz par défaut ; silence tant que le graphe se construit ; cache d'opérateurs ; une soixantaine de familles de nœuds (flux F). |
| Licences des décodeurs et des greffons | Bink Audio et RAD Audio : bibliothèques précompilées de l'éditeur, licence propre. Resonance (accord particulier entre Google et l'éditeur) et Steam Audio (accord particulier avec Valve) : notices du source ; le texte de licence publique n'est pas dans le source. Aucune de ces bibliothèques n'est reprise (DEC-185 : mélangeur écrit par nous). |
| Ordonnancement réel du rappel CoreAudio | Le code ne demande aucune classe temps réel (confirmé). Le traitement par le système est hors source. |
| Taux d'échantillonnage macOS | Jamais lu : 48 kHz fixe, conversion par le système (CL-9). |
| Cadence de remontée des résultats vers le thread de jeu | À chaque mise à jour audio, une tâche unique porte la réverbération courante ; fins de son, enveloppes et temps de lecture partent par leurs propres tâches vers le thread de jeu. |
| Lecteur d'échantillons bruts | Copie par blocs vers un tampon 16 bits puis conversion ; pas de lecture directe (section 7). |
| Occlusion depuis la chaîne audio | Appel direct du monde, course étroite reconnue dans le code (CL-5). |
| Comparateur toujours « vrai » | Chemin atteint seulement si un groupe dépasse son maximum (CL-12). |
| Marge de niveau de plateforme | Multipliée à chaque source avant le mélange ; −6 dB déclaré pour macOS (AUD-F25). |
| Passerelle externe | La plateforme suit le synchroniseur du moteur externe (flux F). |
| Rendu hors temps réel : commande | Activé par un paramètre de ligne de commande de « son déterministe » ; blocs de 256 trames par défaut ; fichier 16 bits (AUD-F28). |

Reste ouvert, avec sa raison :

- La conversion de format de champ sonore et le coût d'un décodeur ambisonique ou binaural `[à vérifier : seul un banc le dit ; aucune mesure dans une spec]`.
- La qualité de la conversion de taux du système et le suivi du périphérique par défaut par l'unité de sortie `[à vérifier : comportement du système d'exploitation, absent du source]`.
- Le contenu de la chaîne principale par défaut (présence d'un limiteur, réverbération de départ) `[à vérifier : assets de contenu binaires, non lisibles]`.
- Les chiffres de latence de la section 11 sont dérivés des constantes lues (1024 trames, 2 blocs, 256 trames, 48 kHz) et du protocole de relève ; ils ne sont pas mesurés. Leur confirmation est un banc (B-AUD-1).
- Le panoramique et la montée mono par défaut (linéaires) se déduisent de l'absence d'initialiseur dans le code et de clé dans la configuration livrée `[à vérifier : lecture de l'objet de réglages à l'exécution]`.
- Les graphes sonores anciens (cues) au-delà de ce qui traverse la chaîne, la capture micro et la plateforme mobile ne sont pas lus.
- Les noeuds du graphe procédural ne sont pas détaillés un à un ; la liste des familles suffit à concevoir leur équivalent.

Valeurs par défaut vérifiées avec leur origine : voir la table de la section 16 (valeurs par défaut). Le moteur de mélange par blocs est annoncé comme le seul actif ; la configuration de base livrée porte pourtant un réglage d'activation du mélangeur à « faux » : aucune lecture de ce réglage n'existe dans le source du runtime, c'est un reste inerte.

Les dépendances vers `assets-chargement-et-streaming` (lecture de morceaux, mémoire des assets) et `core-taches-threads` (pool de tâches, priorités) ne sont pas répétées ici.

## 16. Actions et états pilotables

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| Couper le son de sortie / régler le volume principal | action, réglage | console, ligne de commande, code | oui | Le muet n'existe que hors version finale. |
| Taille de bloc, nombre de tampons en file, nombre de voix | réglage | ligne de commande, fichier de configuration, paramètres du projet | oui (partiel) | Sur macOS : taille de bloc **sans effet** (toujours 1024) ; nombre de tampons en file à 2 par défaut (code de la plateforme), la valeur 1 de la configuration livrée n'étant pas lue, seule la ligne de commande le change. |
| Activer le thread audio, le suspendre | réglage, action | configuration au démarrage, console | partiel | Le mode éditeur l'interdit. |
| Priorité et affinité du thread de rendu | réglage | console | oui | |
| Jouer un son (2D, 3D, composant) | action | script (script visuel), code ; éditeur (aperçu) ; console de débogage | partiel | Deux commandes de débogage (hors version finale, niveau « triche ») jouent un son nommé ou à un chemin, avec rayon, azimut et élévation ; aucune commande générale de jeu (lecture du 2026-12-18). |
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
| Position et orientation de l'écouteur, position d'atténuation de remplacement d'un écouteur | action | code, script du contrôleur de joueur | non | Aucune commande console |
| Intensité et lissage du Doppler d'un son | réglage | éditeur (nœud du graphe sonore) | non | Aucun réglage global ; vitesse du son figée dans le code |
| Définir une règle de concurrence : groupe, portée, règle de résolution, délai de redéclenchement, atténuation par génération | réglage | éditeur (asset), configuration | non | Aucune commande équivalente : trou à ne pas reproduire |
| Créer, démarrer, arrêter, régler le tempo d'une horloge quantifiée ; demander un départ quantifié ; s'abonner aux événements | action | script, code | non | Pas de commande console |
| Rendre N secondes hors temps réel | action | un paramètre de ligne de commande choisit la plateforme hors temps réel ; le rendu de N secondes et l'ouverture du fichier se demandent par code | partiel | Pas de commande console de rendu ; fichier 16 bits (AUD-F28). |
| Choisir le greffon de spatialisation, le format de champ sonore d'un sous-mix, l'ordre ambisonique | réglage | éditeur (paramètres du projet, asset de sous-mix), ligne de commande | partiel | Un indicateur de diagnostic commute la spatialisation en jeu |
| Choisir le format de compression d'une onde, sa décision résident / en flux, ses chunks | réglage | éditeur (asset, paramètres de plateforme) | non | |
| Brancher une passerelle externe sur un sous-mix ou une source | action | script, code, éditeur | non | |
| Démarrer une capture du micro | action | script, code | non | |

Trous à ne pas reproduire : plusieurs actions n'existent qu'en script ou en code (jouer,
mix de catégories, enregistrement), plusieurs lectures ne sont visibles que dans l'éditeur
graphique, et la latence de bout en bout n'est pas observable du tout.

### Valeurs par défaut lues, avec leur origine (2026-12-18)

« Code » : valeur du source, aucune configuration livrée ne la change. « Configuration » : valeur d'un fichier de configuration livré, qui l'emporte sur le code.

| Réglage | Valeur | Origine |
|---|---|---|
| Voix jouées en même temps | 32, plus 8 sources en arrêt avec fondu (40 sources au total) | code |
| Fondu d'arrêt d'une voix | 512 échantillons | code |
| Taux d'échantillonnage du mélangeur | 48 000 Hz | code |
| Bloc de rendu, macOS | 1024 trames, non réglable | code de la plateforme |
| Blocs en file de sortie, macOS | 2 (la configuration livrée dit 1, non lue par la plateforme) | code de la plateforme ; la ligne de commande l'emporte |
| Tampon matériel, macOS | 256 trames, imposé au périphérique par défaut | code |
| Attente maximale du rendu avant échange de périphérique | 5 000 ms (bornes 500 à 5 000) | code |
| Thread audio | actif dans un jeu, inactif dans l'éditeur | configuration |
| Marge de niveau de plateforme, macOS | −6 dB, multipliée à chaque source | configuration |
| Format de compression par défaut du projet | Bink Audio ; macOS : Vorbis | code ; configuration de plateforme |
| Cache de flux | 64 Mio ; blocs de décodage de 4 800 trames, 3 par voix, 2 précachés | code |
| Commandes vers le mélangeur | lots de 128 ; file de 500 au départ, 10 Mo au plus | code |
| Hauteur minimale et maximale | 0,4 et 2,0 | code (réglage du projet) |
| Concurrence d'un son sans réglage propre | 16 sons, résolution « arrêter le plus loin puis le plus ancien », délai de redéclenchement 0, atténuation par génération 1 (aucune), attaque 0,01 s, relâchement 0,5 s, vol de voix sans relâchement | code |
| Atténuation de distance | sphère de 400 cm, décroissance linéaire sur 3 600 cm, −60 dB au maximum en loi naturelle | code |
| Panoramique, montée mono en stéréo | linéaire (0,5 par côté) | code (réglage du projet) |
| Filtre d'absorption de l'air | éteint ; plage 3 000 à 6 000 cm, 20 000 Hz aux deux bouts, filet haut 0 | code |
| Occlusion | éteinte ; si allumée : test toutes les 0,1 s, filtre 20 000 Hz, volume 1, fondu 0,1 s | code |
| Envoi de réverbération | allumé, courbe linéaire, niveau 0,3 à 0,95 | code |
| Intérieurs et extérieurs de zone | volume 1, filtre à sa fréquence maximale, fondus de 0,5 s | code |
| Virtualisation | « recommencer » ; réévaluation toutes les 0,1 à 3 s selon la distance | code |
| Sous-mix : désactivation automatique | allumée, après 0,1 s de silence | code |
| Départ quantifié : préparation à l'avance | 40 ms | code |
| Graphe procédural | 100 blocs par seconde, 48 kHz | code |
| Rendu hors temps réel | blocs de 256 trames | code |
| Doppler d'un nœud de graphe | vitesse du son 33 000 cm/s, intensité 1, lissage éteint, vitesse de lissage 5 | code |

Valeurs figées dans le code qui gênent (complément) : la borne de hauteur de 0,4 à 2,0 (réglage de projet, mais aucune configuration livrée), le nombre de sources en arrêt (8), la préparation de 40 ms d'un départ quantifié, le seuil de 0,1 s des sous-mix silencieux, la vitesse du son du Doppler (33 000 cm/s), le fondu d'arrêt d'une voix (512 échantillons), la taille de bloc macOS (1024, en dur), la priorité nominale et le niveau de priorité Apple du thread de rendu (réglable par console pour la nominale, en dur pour la traduction du niveau), la valeur 48 kHz de repli, la stéréo seule de macOS. La règle n°4 interdit de les figer.
