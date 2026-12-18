# etude-rendu — 2.2 La géométrie … 2.4 Les tables de chemins (DEC-142) (partie 2/2)
Index : [etude-rendu.md](../etude-rendu.md)

### 2.3 Le ciel, l'atmosphère et la météo

#### 2.3.1 En deux minutes

Un ciel réaliste, ce sont cinq travaux qui ne coûtent pas du tout la même chose :

1. **L'air** (atmosphère) : il bleuit le ciel, rougit le soleil couchant, voile les montagnes.
   Le moins cher, car calculable une fois dans de petites tables.
2. **Les nuages** : le plus cher, car chaque pixel demande de « marcher » dans un volume ; on le
   rend supportable en calculant peu de pixels par image et en réutilisant les images passées.
3. **Le brouillard** : de hauteur, presque gratuit ; « volumétrique » (qui reçoit les rayons de
   lumière et les ombres), il coûte une grille 3D par image.
4. **Le ciel de nuit** : soleil, lune et étoiles placés d'après la date, l'heure et le lieu ; il
   faut des données dont la licence compte.
5. **La météo** : pluie, neige, surfaces mouillées, foudre, vent ; surtout des effets sur les
   matières et les particules, reliés à une seule « météo ».

Deux constats sur le moteur web **source** (`trillion3d-niveaux-de-rendu.md` §2.7,
`trillion3d-lumiere-et-reflets.md`) : il a déjà une atmosphère par tables (transmittance 256×64,
diffusion multiple, perspective aérienne par tranches), des nuages tracés par rayons dans un
volume de bruit, un brouillard de hauteur, un volume de brouillard (8 pixels × 128 tranches,
historique 0,9), des rayons de lumière en demi-résolution et une capture du ciel en cube (2
faces par image, neuf harmoniques) ; et **aucun niveau de rendu n'écrit de réglage de nuage** :
les nuages ont un seul réglage quel que soit l'appareil. C'est le premier trou à combler.

#### 2.3.2 L'atmosphère physique

Quand la lumière du soleil traverse l'air, les petites molécules (diffusion de Rayleigh) renvoient
surtout le bleu ; les poussières et gouttelettes (diffusion de Mie) renvoient la lumière vers
l'avant (halo blanc autour du soleil, brume) ; l'**ozone**, couche d'air haute, absorbe un peu de
rouge-orangé et donne le bleu profond du crépuscule. Sans ozone, le coucher de soleil vire au
vert-jaune sale. **source** (Hillaire 2020, liste des ingrédients « Ozone absorption ») ;
**inférence** pour la raison physique, non relue dans une source précise.

Trois familles :

| Famille | Idée | Points forts | Points faibles |
|---|---|---|---|
| **Formules ajustées** (Preetham, Hosek-Wilkie 2012) | une formule donne la couleur du ciel selon le soleil et la turbidité (trouble) | presque gratuit ; Hosek-Wilkie est spectral et tient compte de l'albédo du sol | pas de vue depuis l'espace, pas de perspective aérienne, soleil sous l'horizon limité (**source** résumé ; limites **inférence**) |
| **Tables précalculées** (Bruneton 2008/2017) | toute la diffusion, rebonds multiples compris, dans de grandes tables 3D/4D lues ensuite | très fidèle, référence de la littérature | précalcul lourd quand l'atmosphère change ; tables 4D grosses ; pas d'ombre douce des nuages ; artefacts d'horizon **source** (diapositives de Hillaire 2020, « Limitations ») |
| **Petites tables rafraîchies à la demande** (Hillaire 2020) | quatre petites tables recalculées quand l'air ou le soleil change ; l'image n'en fait que des lectures | s'adapte en direct ; coût indépendant de la résolution ; sert aussi à la perspective aérienne | la diffusion multiple est une approximation |

**Bruneton (précalculé)** : implémentation de référence publique de 2017, avec couche d'ozone,
rendu spectral ou approché en luminance, documentation
(https://ebruneton.github.io/precomputed_atmospheric_scattering/). **source** La licence n'est
pas écrite sur la page lue ; probablement de type BSD à trois clauses : **non vérifié**. On en
retient (a) les rebonds multiples précalculés et (b) le rendu **spectral** (quelques longueurs
d'onde au lieu de trois couleurs, converties à la fin) ; la page note que la version approchée
donne « presque les mêmes résultats ». **source**

**Hillaire 2020** : « A Scalable and Production Ready Sky and Atmosphere Rendering Technique »,
Eurographics Symposium on Rendering / Computer Graphics Forum 39(4), 2020 (diapositives :
https://blog.selfshadow.com/publications/s2020-shading-course/hillaire/s2020_pbs_hillaire_slides.pdf).
**source** Le texte complet n'a pas pu être lu (accès refusé) ; tout vient des diapositives.
Quatre tables :

- **transmittance** (la lumière qui traverse l'air jusqu'à un point) : 256×64 dans les
  implémentations connues (résumé tiers et valeur du moteur web) **source** ;
- **diffusion multiple** (les rebonds multiples approchés d'un coup) : 32×32 (résumé tiers)
  **source** ;
- **vue du ciel** (couleur selon la direction, basse résolution) : 96×50 (résumé tiers) **source** ;
- **perspective aérienne** (grille 3D devant la caméra, voile bleuté selon la distance) :
  32×32×16 (résumé tiers) **source**.

Coûts annoncés (GTX 1080, chiffres ambigus dans mon extraction du PDF) : construire les tables
environ 1,03 ms, rendre le ciel en 720p environ 0,14 ms, total annoncé environ 0,31 ms ; ces
trois chiffres ne se recoupent pas : **non vérifié**. À retenir seulement : de l'ordre de la
milliseconde au pire, une fraction de milliseconde en régime stable. Un résumé tiers cite
environ 0,5 ms pour la transmittance et 1 ms pour l'ensemble sur un iPhone 6s (**non vérifié**) ;
une réimplémentation tierce mesure 0,036 ms pour la table de vue du ciel sur une GTX 1060
(https://www.github.com/AirGuanZ/AtmosphereRenderer, **source**, mesure de l'auteur).

Limites écrites par l'auteur : la diffusion multiple approchée marche pour une diffusion
« isotrope » mais s'écarte si elle devient directionnelle ; pour des coefficients très forts et
colorés, la teinte dérive de la référence ; les ombres douces des nuages sur l'air ne sont pas
directement prises en charge. **source** (diapositives) Proposition de l'auteur : une **carte
d'ombre de Beer** (on stocke la courbe de transmission d'un milieu homogène plutôt qu'une
profondeur), qui évite l'assombrissement à tort avec la distance au plan de nuages et sert à
l'auto-ombrage des nuages. **source**

**Rendu spectral et ordre de diffusion** : 8 à 16 longueurs d'onde au lieu de 3 ; couchers de
soleil et ozone plus justes, comparaison plus fidèle à une référence (C-11) ; coût multiplié par
le nombre de longueurs d'onde mais sur de petites tables qui ne changent que si le soleil
bouge. **inférence** Une diffusion simulée explicitement sur les ordres 2 à 4, le reste par
l'approximation, pour un niveau « référence » : **inférence**, aucune source lue ne donne le gain
visible.

**Soleil, lune, étoiles** :

- Positions d'après date, heure, lieu : formules de Jean Meeus, *Astronomical Algorithms* ; des
  bibliothèques Rust existent (`astro`, MIT, certaines versions retirées ; `meealgi`, Apache-2.0
  ou MIT, 2017, édition Rust ancienne). **source** (docs.rs, lib.rs) Les licences du livre ne sont
  pas celles du code : **non vérifié**. L'algorithme du soleil et de la lune tient en quelques
  centaines de lignes : le moteur peut l'écrire lui-même (nos noms, sans dépendance), le tester
  contre des valeurs d'almanach, précision de quelques secondes d'arc, bien au-delà du besoin
  visuel. **inférence**
- Phases de la lune par l'angle d'élongation ; éclairement nocturne jusqu'à environ un
  demi-millième de celui du soleil en pleine lune (ordre de grandeur de photométrie, **inférence**) ;
  éclipses, lumière cendrée, lumière zodiacale en options de luxe.
- Étoiles à trois niveaux (**inférence**) : (1) une image du ciel étoilé en carte sphérique,
  simple mais figée ; (2) un **catalogue d'étoiles** (position, magnitude, couleur), points
  lumineux qui scintillent et tournent avec l'heure sidérale ; le catalogue Hipparcos compte
  environ 118 000 étoiles ; ses conditions de réutilisation et celles du catalogue Yale :
  **non vérifié** ; (3) la **Voie lactée** en image : la carte du ciel de Gaia (ESA) est sous
  licence **CC BY-SA 3.0 IGO** (attribution et partage dans les mêmes conditions).
  **source** (https://www.cosmos.esa.int/en/web/gaia/milky-way) C'est un frein pour une image
  livrée comme ressource : voir « Questions pour le mainteneur ». Stellarium est sous GPL
  (de mémoire, **non vérifié**) : on ne reprend rien de lui.
- Adaptation de l'œil : la nuit la vision « scotopique » est plus bleutée et moins colorée ; une
  option de « vision de nuit » dans l'exposition donne un réalisme que peu de moteurs offrent.
  **inférence**
- Crépuscule : civil (0 à −6°), nautique (−6 à −12°), astronomique (−12 à −18°) (définitions
  astronomiques courantes, **inférence**) ; avec l'ozone, la table de vue du ciel donne l'heure
  bleue sans rien ajouter ; l'ombre de la Terre sur le ciel sort de la même physique si le calcul
  inclut la sphère terrestre. **inférence**

#### 2.3.3 Les nuages volumétriques

Un nuage est un **volume** : chaque point a une densité. Pour dessiner un pixel, on envoie un
rayon qui avance par pas (« ray marching »), on lit la densité à chaque pas, et on calcule la
lumière qui y arrive par d'autres petits rayons vers le soleil. Un résultat de qualité demande de
l'ordre de 128 pas par rayon avec 6 pas de lumière chacun (technique de base ; l'article de 2016
propose d'en retirer 15/16). **source** (https://arxiv.org/pdf/1609.05344.pdf, résumé de
recherche) À 4K, impossible sans astuces.

| Système | Idée | Coût annoncé | Source |
|---|---|---|---|
| **Horizon Zero Dawn / Nubis (2015, 2017)**, Guerrilla | cartes de météo 2D (couverture, type, précipitation) + bruit Perlin-Worley 3D ; marche par rayons ; un pixel sur 16 mis à jour (blocs 4×4) : 16 images de latence, image pleine | moins de 2 ms sur PS4 (résumé de recherche) | guerrilla-games.com (« Nubis », « horizon-zero-dawn ») ; 1/16 : diapositives de Hillaire **source** ; 2 ms : **non vérifié** |
| **Nubis Evolved (2022)** | nuages de ciel, d'environnement et d'effets ; cycle jour/nuit ; atténuation des artefacts temporels sur nuages rapides ; lumière interne | environ 2 ms pour les « définitions de nuages de ciel » | diapositives SIGGRAPH 2022 **source** ; détail temporel **non vérifié** |
| **Nubis³ (2023)** | du 2,5D à des **voxels** : champ de distance compressé pour accélérer la marche, modélisation par simulation de fluide, montée en résolution sans goulot de mémoire, approximations pour bords sombres et lueur intérieure | non publié sur la page lue | https://www.guerrilla-games.com/read/nubis-cubed **source** ; coûts **non vérifié** |
| **Frostbite (Hillaire 2016)** | nuages et brouillard dans un cadre physique unifié ; intégration analytique pour que la luminosité ne dépende pas du pas | non lu | diapositives **source** ; coûts **non vérifié** |
| **Red Dead Redemption 2 (Bauer 2019)** | un seul tracé pour nuages proches et brouillard ; atmosphère composée à part ; quart de résolution + lissage temporel : résultat immédiat mais plus flou | non publié | via les diapositives de Hillaire 2020 **source** ; présentation de Bauer non lue |
| **Flight Simulator 2024** | aucune source officielle ; les forums décrivent des voxels et une reconstruction temporelle | | **non vérifié** |
| **Nuages matériaux de l'app de référence (Hillaire 2020)** | une couche décrite par un graphe de matière ; diffusion multiple physique ; ombre de Beer | non lu | diapositives **source** (comparaison seulement) |
| **« Clouds in the Cloud », HPG 2023** | cache densité et lumière sur des sphères aux hauteurs des couches | non lu | résumé https://diglib.eg.org/handle/10.2312/hpg20231138 **source** ; contenu **non vérifié** |

Techniques à retenir :

1. **Cartes de météo** : une image 2D en coordonnées monde (couverture, type, précipitation) qui
   décide quels nuages existent où ; faite de bruits qui défilent, en partie peinte à la main
   (message de l'auteur de Nubis, résumé de recherche **source**). C'est la prise d'art-direction.
2. **Réutilisation dans le temps** : une fraction des pixels par image (1/16 chez Guerrilla, un
   quart de résolution chez Rockstar) et un historique. Danger : traînées sur nuages rapides ou
   caméra qui tourne, ce que « Nubis Evolved » dit traiter (**source** titre et résumé ; méthode
   précise non lue). **inférence** : mieux vaut une résolution réduite plus un historique filtré
   avec rejet quand la vitesse apparente dépasse un seuil, qu'un motif fixe de 16 images.
3. **Lumière multiple dans le nuage** : les « octaves » de Wrenninge (Oz, SIGGRAPH 2013) : plusieurs
   versions de l'éclairage où l'on divise épaisseur optique, diffusion et directionnalité à chaque
   octave, puis on les additionne ; pensées hors temps réel et reprises en temps réel (une thèse
   de l'université de Washington annonce 2 à 3 ms : résumé, **non vérifié**).
   (https://history.siggraph.org/learning/art-directable-multiple-volumetric-scattering-by-wrenninge,
   **source**) Les « bords sombres et lueur intérieure » de Nubis³ visent le même but. **source**
4. **Ombres de nuages au sol** : la carte de Beer lue par le soleil, l'air et le brouillard. Le
   moteur web a déjà une « ombre des nuages » dans la passe du soleil. **source**
5. **Éclairage du ciel par les nuages** : un ciel couvert est la plus grosse source de lumière
   diffuse : la capture du ciel pour la lumière doit contenir les nuages, sinon un ciel gris éclaire
   comme un ciel bleu. **inférence**
6. **Plusieurs couches** : cirrus, cumulus, stratus ; une couche = une altitude, un profil de
   densité, une carte ; jusqu'à trois couches en option, coût proportionnel. **inférence**

Coût sur la machine de référence : les 2 ms de Guerrilla sont sur PS4 (2013). Le M2 Max est plus
puissant mais sans unité de rayons ni bande passante d'un PC haut de gamme ; 1 à 2 ms pour un
réglage « élevé » sans effort est une attente, avec un surcoût à 4K : **inférence**, à fixer par
un banc.

#### 2.3.4 Brouillard et rayons de lumière

- **Brouillard de hauteur** : densité qui diminue avec l'altitude, exp(−k·(h − h0)), calculée en
  forme fermée dans le shader d'objet ; le moteur web le fait avec une couleur tirée du ciel et un
  lobe solaire. **source** Défaut classique : atmosphère et brouillard superposés sans accord
  comptent deux fois le voile lointain ; le design dit lequel gouverne quelle plage de distance.
  **inférence**
- **Froxels** : cases d'une grille 3D collée à la caméra. Wronski (SIGGRAPH 2014, Ubisoft) a posé la
  méthode (grille remplie par calcul : lumière diffusée, lumières locales, ombres) ; Hillaire
  (Frostbite, 2015) l'a refaite de façon physique avec nuages et atmosphère ; The Last of Us Part II
  l'a utilisée en production. **source** (frostbite.com 2015 ; SIGGRAPH History) Chiffres en
  millisecondes : non trouvés, **non vérifié**. Moteur web : 8 px × 128 tranches, historique 0,9,
  16 échantillons au plus haut niveau. **source**
- Points à traiter (**inférence**, sauf mention) : réutilisation temporelle avec rejet quand la
  lumière bouge ; le brouillard lit les ombres des lumières (les cartes d'ombre de P3c doivent être
  lisibles depuis la grille) ; un **cadre unique avec les nuages** (approche de Bauer) évite un
  raccord visible (**source**, diapositives de Hillaire) ; au-delà de la grille (par exemple 200
  m), la perspective aérienne prend le relais, raccord difficile ; volumes locaux (brume de rivière,
  fumée) ; rayons de lumière gratuits dans un brouillard volumétrique avec ombre, flou radial écran
  seulement en repli de bas niveau (demi-résolution, 3 passes dans le moteur web **source** ; faux
  dès que le soleil sort de l'écran).
- **Brume, poussière, humidité** : un paramètre de turbidité module les coefficients de Mie ;
  peu coûteux (il ne coûte que quand il bouge). **inférence**

#### 2.3.5 La météo

**Un seul état qui pilote tout** (**inférence**, appuyée par la carte de météo de Guerrilla) :
couverture, type, humidité/turbidité, vent, précipitation, température, foudre. C'est la seule
entrée du ciel, du brouillard, de la pluie, des surfaces, du son et de la lumière. Chaque réglage
est déclaré, chaque changement est une commande. Pour les transitions, **faire avancer la carte**
(les nuages se déplacent avec le vent) plutôt que mélanger deux cartes (les nuages fondraient) :
plus naturel, plus simple pour la réutilisation temporelle ; les petites tables du ciel se
recalculent pendant la transition, acceptable.

- **Pluie** : trois couches classiques (Tatarchuk, SIGGRAPH 2006,
  https://advances.realtimerendering.com/s2006/Tatarchuk-Rain.pdf : **source**, contenu exact non
  relu en entier) : traînées proches, gouttes sur l'objectif ou la fenêtre, brume lointaine, plus
  éclaboussures, ondulations dans les flaques. Le moteur web a des particules de pluie en sprites
  alignés sur la vitesse (`trillion3d-particules.md` l.30), sans éclairage ni ombre des
  particules (l.694) : un défaut sous un réverbère. **source**
- **Neige** : flocons plus lents, avec turbulence, éclairés, plus accumulation. **inférence**
- **Occlusion de la pluie** : une carte de hauteur du dessus lue par chaque goutte. **inférence**
- **Surfaces mouillées, flaques, neige** : un matériau mouillé est plus sombre et saturé, plus
  lisse, avec un Fresnel plus fort ; les flaques par un masque dans les creux ; la neige par un
  masque sur les surfaces tournées vers le ciel ; la neige sur surface mouillée forme de la glace.
  **source** (exemples de la communauté et d'Unity, blog 3dworldgen ; aucun talk de studio relu ;
  pratique standard, **inférence**). Pour le moteur : un « état de surface » (humidité, neige) dans
  une carte monde basse résolution autour de la caméra, lue par le shader de matière avec **une
  seule branche**, au lieu d'un shader de plus par matériau. **inférence**
- **Vent** : un champ (direction, force, rafale) lu par les nuages, les arbres et l'herbe, les
  particules, les vagues, le son : **une seule source**. **inférence** Le moteur web suit le vent
  dans les particules ; pour la végétation : **non vérifié**.
- **Foudre** : événement, trait lumineux dans le volume, lumière courte et intense par le chemin du
  soleil, tonnerre retardé ; coût nul hors éclair. **inférence**
- **Arc-en-ciel** : cône d'environ 42° autour du point opposé au soleil (fait d'optique connu,
  **inférence**, non sourcé ici) ; lecture de la densité de gouttelettes, petit calcul d'angle.
  **Brume de chaleur, mirages, halos, parhélies, couronnes** : effets d'image ou options de très
  haut réalisme ; aucune source lue sur le temps réel. **inférence**
- **Cycle jour/nuit** : la position du soleil et une horloge du monde réglable (vitesse, date,
  lieu, latitude, saison) ; les tables ne se recalculent que si le soleil a bougé de plus qu'un
  seuil réglable. **inférence**

#### 2.3.6 Le ciel et la lumière globale

Le ciel est la plus grosse source de lumière indirecte d'une scène extérieure : (1) la **lumière
du ciel** (cube capturé réduit à neuf harmoniques, neuf nombres qui décrivent grossièrement la
lumière venant de chaque direction) ; le moteur web capture 2 faces par image, ce qui bloque la
boucle d'images (difficulté D-38) ; le natif capture sur une file de travail asynchrone, sans
bloquer, et seulement quand le ciel a changé de plus qu'un seuil (le moteur web : plus de 4× sur la
couleur du soleil ou du ciel pour une mise à jour complète) **source** pour les faits du moteur
web, **inférence** pour la marche à suivre ; (2) l'**occlusion du ciel** (part du ciel visible
depuis un point : le moteur web la fait par SDF, 9 cônes, quand le ciel est dynamique **source**) ;
en natif, les sondes de P3c plus de l'occlusion à l'écran ; **un ciel changeant ne doit pas
obliger à tout recalculer** (ne repasser que la couleur d'entrée des sondes) ; (3) **les nuages
comme couvercle** : un ciel couvert réduit le soleil et augmente le diffus ; les harmoniques se
calculent avec nuages. **inférence**

**Exposition** : le ciel peut être 10 000 fois plus lumineux que l'ombre. Le moteur web écrit toute
lumière préexposée et coupe à 32 256 par canal (demi-flottants) **source** ; le natif peut stocker
plus large (question Q-8 du dépôt). Le soleil dans l'image doit être limité (pour ne pas faire
exploser le flou), pas la lumière qu'il donne. **inférence**

#### 2.3.7 Ce qui se recalcule, et ce que coûte un ciel immobile (inférence)

| Élément | Ce qui le fait changer | Régime stable |
|---|---|---|
| Table de transmittance | l'atmosphère (rare) | 0 |
| Table de diffusion multiple | atmosphère + angle du soleil | 0 tant que le soleil bouge sous le seuil |
| Table de vue du ciel | angle du soleil, altitude de la caméra | 0 si stables |
| Perspective aérienne | caméra, soleil, ombre des nuages | recalcul si la caméra bouge de plus qu'un seuil, sinon lecture seule |
| Capture du ciel pour la lumière | soleil + nuages + atmosphère | file asynchrone, au-delà d'un seuil |
| Nuages | vent, carte de météo, caméra | historique réutilisable si caméra et soleil fixes |
| Brouillard volumétrique | lumières, ombres, densité, caméra | grille à chaque image sauf si tout est immobile |
| Étoiles, lune | heure du monde | quelques opérations par image |

Le cas « on ne touche à rien » se mesure par un banc de non-régression : la somme des passes du
ciel, quand rien ne change, doit coûter une lecture de table par pixel plus la composition. Cible à
fixer par un banc. **inférence** D16 le demande déjà (« Un soleil qui ne bouge pas ne coûte rien »,
`P3c-image-complete.md` l.66).

#### 2.3.8 Ce que l'app de référence fait mal, et ce qui a été difficile dans le moteur web

Comparaison seulement :

- la diffusion multiple suppose un air isotrope et dérive avec des coefficients forts et colorés ;
  l'ombre douce des nuages sur l'air n'est pas native **source** (limites écrites par Hillaire) ;
- la perspective aérienne est une grille de profondeur limitée (début à 100 m par défaut dans la
  documentation) : au-delà, les objets lointains manquent de voile ; réglage manuel **source**
  (forum Epic, « SkyAtmosphere in a miniature world ») ;
- nuages plus sombres en bas avec diffusion multiple approchée ; nuages non éclairés par le ciel
  dans le tracé de chemin **source** (forum Epic) ;
- artefacts rapportés par des utilisateurs (ombres de nuages, bandes sur brouillard et nuages
  lointains, nuages mal réfléchis quand le centre de planète est déplacé) : **non vérifié**, pas des
  défauts confirmés ;
- Unity rapporte que la diffusion multiple du brouillard ignore l'opacité des nuages à cause de
  l'ordre de rendu **source** (documentation HDRP) : le rangement des passes est un problème
  général.

À faire mieux (**inférence**) : un seul cadre pour nuages, brouillard et air ; une ombre de Beer dès
le premier jour ; une perspective aérienne dont la profondeur suit la caméra ; un banc qui compare
chaque niveau à un tracé de chemin de référence (C-11).

Difficultés du moteur web (**source**, `trillion3d-lumiere-et-reflets.md`,
`trillion3d-niveaux-de-rendu.md`) : capture du ciel qui tient la boucle d'images (D-38) ;
débordement des demi-flottants (D-33) ; ciel uniforme et sol blanc qui varie selon la hauteur des
sondes (D-30) ; un lieu éclairé par le ciel seul ne rebondit rien (D-32) : tout ce qui donne de la
lumière doit armer les sondes (le natif garde la règle, EX-28) ; des réglages de ciel rangés dans
un autre groupe que leur sujet et une documentation qui se contredit ; aucun réglage de nuage par
niveau ; ciel et particules qui ne s'éclairent pas entre eux.

#### 2.3.9 Les niveaux de rendu : ce qui doit être réglable

Grille de départ (DEC-138 : « chacune [option] un réglage par niveau de rendu », T-REG-2), d'après
les cinq niveaux du moteur web : `smooth` (modeste, web), `balanced`, `fine`, `max` (défaut),
`cinematic`. **Les valeurs sont des points de départ à valider par banc, aucune n'est mesurée.**
**inférence** Le niveau sans plafond (DEC-141) s'ajoute au-dessus : voir § 2.3.10.

| Réglage | smooth | balanced | fine | max | cinematic |
|---|---|---|---|---|---|
| Atmosphère : tables | 3 couleurs, petites | 3 couleurs | 3 couleurs, ozone | 8 longueurs d'onde | 16 longueurs, ordres 2 à 4 explicites |
| Perspective aérienne : tranches | 8 | 16 | 16 | 32 | 64, profondeur adaptée à la caméra |
| Étoiles | image | image | catalogue | catalogue + scintillement | catalogue + Voie lactée + adaptation à la nuit |
| Nuages : couches | 1 | 1 | 1 à 2 | 2 à 3 | 3 + cirrus fin |
| Nuages : résolution du tracé | 1/16 | 1/16 | 1/8 | 1/4 | 1/2 |
| Nuages : pas de marche / de lumière | 32 / 3 | 48 / 4 | 64 / 5 | 96 / 6 | 128+ / 8 |
| Nuages : diffusion multiple | 1 octave | 2 | 3 | 4 | 5 + ombre de Beer pleine résolution |
| Ombre des nuages au sol | non | carte statique | carte de Beer | + atmosphère | + ombre colorée proche |
| Brouillard volumétrique | off | 16 px × 64 | 8 px × 128 | 8 px × 128, ombres | 4 px × 128, 16 échantillons, ombres des lumières locales |
| Rayons de lumière | flou radial | flou radial | grille | grille | grille + nuages |
| Pluie, neige | peu | normal | éclairées | + éclaboussures | ombres, gouttes sur l'objectif |
| Surfaces mouillées, neige | masque par matériau | carte monde | carte monde | + flaques actives | + ondulations, glace |
| Foudre, arc-en-ciel | foudre simple | + arc-en-ciel | idem | + brume de chaleur | + halos |
| Seuils de recalcul | larges | moyens | moyens | fins | très fins |

Le soleil et la lune d'après date et lieu, et le brouillard de hauteur, sont partout activés.

#### 2.3.10 Comment le ciel monte sur une machine plus puissante (DEC-141)

- Un niveau **sans plafond** au-dessus de `cinematic` : plus de longueurs d'onde, tracé des nuages
  jusqu'à la résolution pleine, couches de nuages en nombre libre, froxels plus fins, tous les
  ordres de diffusion explicites ; chaque nombre est un réglage dont le défaut se lit sur la
  machine. **inférence**
- **Rayons matériels** : le ciel éclairé par rayons (nuages éclairés et ombres des nuages sur le
  terrain par vrais rayons, capture du ciel plus riche) est un chemin de P10 sur les appareils qui
  en ont. **inférence** (le rapport de ciel le range en P10.)
- **Grande échelle** : planète entière, très grandes distances (P10, P6c). **inférence**
- Un écran à haute définition ou haute cadence monte le coût des nuages et du brouillard, pas celui
  des tables : le tracé par fraction de pixels s'adapte au budget. **inférence**

### 2.4 Les tables de chemins (DEC-142)

Le mainteneur a tranché (DEC-142, 2026-11-18) : **aucune fonction n'est absente parce que le M2
Max ne la porte pas**. Chaque chemin est écrit ; il est choisi **au démarrage d'après les
capacités lues sur le matériel** (famille GPU, jeu de fonctions déclaré par le pilote), jamais
d'après un nom de machine ; il se relit et se force par commande et par réglage ; une fonction que
le matériel ne porte pas est **bloquée** (visible, avec la raison), jamais retirée ; un chemin qui
ne s'exécute pas ici est « conçu sans être mesuré » jusqu'à ce qu'une machine qui le porte le
mesure. Dans cette étude, aucun chemin M3 et plus n'est « remis à plus tard » : ceux de P10 sont
des chantiers qui écrivent des chemins complets, pas des reports. Chaque design concerné tient sa
table (capacité demandée, chemin pris, repli, état). Tables de départ, d'après les faits de
§ 2.0 (**inférence** ; l'état « mesuré » vaut pour une mesure à venir sur la machine de
référence : aucun chemin n'est mesuré aujourd'hui) :

**Géométrie**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| Mesh shaders avec dessin lancé par le GPU (Apple9) | tri par object shader, dessin de mesh indirect | voie A lancée par le processeur, puis voie B | conçu sans être mesuré |
| Mesh shaders (Apple7) | voie A, élimination par object shader | voie B (calcul + dessin indirect) | à mesurer (B1) |
| Aucun mesh shader | voie B | — | à mesurer (B1) |
| Atomiques 64 bits min/max (Apple8, macOS) | rastérisation logicielle `profondeur\|identifiant` | deux écritures 32 bits | à mesurer (B2) pour le premier ; le second conçu sans être mesuré tant qu'aucune machine ne le prend comme chemin |
| Jeu complet des atomiques 64 bits (Apple9) | idem, avec les opérations supplémentaires utiles à la visibilité | min/max seul | conçu sans être mesuré |
| Garantie de progression (Apple11) | traversée par files persistantes | traversée par niveaux | conçu sans être mesuré ; la traversée par niveaux se mesure (B5) |
| Rayons matériels ou structure de paquets (Mega Geometry) | paquets en structure d'accélération | rayons logiciels sur paquets | conçu sans être mesuré |

**Lumière**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| Unité de rayons dédiée (Apple9, NVIDIA, AMD) | rayons matériels en chemin principal, sondes en caches de radiance (P10) | rayons de l'API de Metal sur unités ordinaires, puis sondes et passes à l'écran | conçu sans être mesuré |
| Rayons dans le calcul (Apple6) | étage optionnel (miroirs, ombres dures, visibilité) | champ de distance ou sondes seules | à mesurer (B12) |
| Aucun rayon | sondes mises à jour dans le temps + passes à l'écran (P3c) | précalcul (sondes cuites) | à mesurer (B11, B13) |
| MetalFX débruitant | débruiteur Apple | débruiteur à nous | à mesurer (B14) ; non vérifié aujourd'hui |
| Débruiteur appris NVIDIA | Ray Reconstruction | débruiteur à nous | conçu sans être mesuré |
| Sortie EDR (écran compatible) | flottant 16 bits étendu | SDR avec tonalité | à mesurer (B18) |

**Ciel**

| Capacité demandée | Chemin pris | Repli | État |
|---|---|---|---|
| File de calcul asynchrone | tables et capture du ciel en parallèle | même file que le graphique, étalée sur plusieurs images | à mesurer (B16) |
| Rayons matériels | ciel et nuages éclairés par rayons (P10) | tables et nuages par marche de rayons dans un volume | conçu sans être mesuré |
| Mémoire et calcul suffisants | niveau sans plafond (nombre de longueurs d'onde, couches, résolution) | `cinematic`, puis niveaux inférieurs | à mesurer (B16) pour les niveaux jusqu'à `cinematic`, le reste conçu sans être mesuré |

**Comment valider sur cette machine un chemin qui n'y tourne pas** (DEC-142 point 3,
**inférence** pour la mise en œuvre) :

1. **Compilation** : chaque shader de chaque chemin est compilé, à chaque contrôle, pour la famille
   GPU visée (Apple9 par exemple), même sans pouvoir l'exécuter ; une erreur de compilation fait
   échouer le contrôle. Pour Vulkan et D3D12, la compilation des shaders vers leurs formats
   (SPIR-V, DXIL) fait de même.
2. **Tests de sélection avec des profils de capacités simulés** : une table de profils (M2, M3, M4,
   un GPU NVIDIA avec rayons, un GPU sans mesh shader) alimente le sélecteur de chemin ; le test
   vérifie, pour chaque profil, le chemin pris, le repli, l'état « bloqué » et la raison affichée,
   sans GPU. Le sélecteur ne lit que les capacités, jamais un nom de machine.
3. **Exécution contrôlée de ce qui peut l'être** : un chemin dont le résultat se vérifie sans la
   fonction (par exemple, le même rendu avec le chemin de repli forcé par commande) est comparé
   pixel à pixel au chemin principal sur cette machine ; ce qui ne se compare pas reste « conçu sans
   être mesuré ».
4. **Le rapport** liste, pour chaque système, les chemins mesurés et ceux conçus sans être mesurés.

---

