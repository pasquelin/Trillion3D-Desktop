# Terrain et végétation de Trillion3D — partie 2/3
Index : [trillion3d-terrain-et-vegetation.md](013-trillion3d-terrain-et-vegetation.md)

## 7. Journal des difficultés

Chaque entrée : symptôme, cause, correction retenue, pistes abandonnées. Commits du dépôt Trillion3D.

### D-1. Fissures entre composants de niveaux différents
Les deux côtés n'ont pas les mêmes sommets. **Correction** : le côté fin est effondré sur la grille du côté grossier, positions et normales
identiques au bit, les deux niveaux d'un côté pendant un changement, coin en normale de niveau 0 (`d206c63ef0`). **Suites** : une écriture dans
la portée de normale d'un côté effondré le réeffondre, sinon **couture d'ombrage** au bord (`363e9dfea1`) ; des trous écrits près d'un bord ne
recoupent que le composant qui porte les quads (`846fadbf05`). Le banc exact de non-régression n'a pas été lu [à vérifier].

### D-2. Sauts de niveau (popping)
Un changement dont les pages ne sont pas résidentes montre un trou ou le mauvais niveau. **Correction** : l'ancien niveau reste dessiné
jusqu'à ce que toutes les pages du nouveau le soient, aucun autre changement ne démarre entre-temps, le niveau plus fin est gardé d'avance,
le niveau est choisi sous le pixel avec 10 % d'hystérésis (origine à établir, 8.3). La même marge a été réutilisée par le mainteneur pour le niveau de détail des ombres sous pression :
sans elle, chaque page d'ombre était redessinée à chaque franchissement de marche (`3617c9eee8`). Aucun fondu entre niveaux n'a été lu : c'est
la règle sous le pixel qui évite le saut.

### D-3. Niveau le plus fin gardé à cause d'un trou (ouvert)
Un composant qui contient le contour d'un trou garde son niveau le plus fin même de très loin (l'erreur d'un quad mixte vaut au moins sa
diagonale). Le niveau de détail et la portée comptent en unités du terrain, sans l'échelle du nœud : un terrain aux échantillons non carrés
s'étire sur un axe. **Contournement de l'éditeur** : pas de trous sauf complétion de dernier recours, `quad` pris au plus court pas. Les
correctifs sont « en file » dans le moteur (`ecarts-moteur.md`).

### D-4. L'éditeur découpait un maillage compilé par bloc de relief
Un terrain 1025² occupait le fil principal 3 à 5 minutes après l'ouverture (184 à 295 s selon les mesures) : environ 500 `Blob` et adresses
`blob:` par seconde, des tâches longues sur 20 à 100 % de chaque fenêtre de 5 s, un viewport figé ; sans le terrain, moins de 5 s. **Cause** :
chaque bloc réécrit était redécoupé en pages servies une à une par `URL.createObjectURL` (56 adresses par déplacement du pinceau).
**Corrections** : pages lues sans Blob et tenues jusqu'à l'arrivée des neuves (2026-11-10, « à mesurer de nouveau »), puis **abandon de
l'approche** : le terrain du moteur dessine tout (`9f608096`, 2026-11-12). C'est la piste abandonnée la plus coûteuse.

### D-5. Bloc réécrit pendant sa coupe : image figée sur l'ancienne
La ressource prenait la version de la géométrie après l'attente de la coupe ; une réécriture arrivée entre les deux était tenue pour lue, et le
bloc restait dessiné comme avant, pour toujours. **Correction** : la ressource est estampillée de la version lue avant sa coupe, et les racines qui
rejoignent après une réécriture prennent ses boîtes à la jonction (`a97ef2ff0a`). Mesuré sur Dawn : le bloc restait à 32 772 pixels rouges quand
l'ouverture fraîche du bloc édité en donne 32 905 ; après correction, chaque image rejoint l'ouverture fraîche. **Piste abandonnée côté éditeur** :
espacer de trois images les envois d'un bloc, parce qu'une géométrie rejointe en cours de marche n'était jamais dessinée ; supprimé quand le moteur
l'a corrigé (`323e8182`, `f808288ddc`).

### D-6. Une géométrie devenue dynamique le reste
Un bloc changé sur deux images de suite devenait dynamique pour de bon : un seul niveau de pages, pas d'arbre pour les rayons, pas de champ de
distance, lignes marquées « animées » (le lissage temporel y voit un mouvement éternel). **Correction** : une géométrie que le monde a rendue
dynamique redevient statique après une demi-seconde sans écriture ; sa prochaine écriture la rend dynamique aussitôt (`aef7b9d7e1`). Une géométrie
déclarée dynamique ne se repose jamais.

### D-7. Collision : une écriture hors de la plage du champ
Un champ plat à 1,5 m a une plage d'un micromètre : des hauteurs abaissées à 0,5 m restaient à 1,5 m et le cube posé dessus ne tombait jamais.
**Cause** : Jolt quantifie les hauteurs sur la plage qu'elles couvrent à la création, chaque bloc au nombre de bits qu'il demande, et écrête hors
plage. **Correction** : champ fait sur la plage avec 64 m de marge, à 16 bits ; une écriture dans la plage reste en place, aussi fine qu'un champ
refait ; hors plage, le champ est refait, **décidé avant d'écrire** pour que le champ refait lise des hauteurs intactes (`4d6a920848`,
`e748d4aa03`). Premier essai abandonné : relire après écriture, les voisins requantifiés restaient faux (5 mm sur une pente de 1 cm/m).

### D-8. Collision : des corps traversent un sol écrit en place
Après une écriture en place, des corps tombaient à −18,65 m alors qu'un rayon vers le bas touchait le champ. **Cause** : une erreur de la
bibliothèque dans la reconstruction de sa hiérarchie de plages quand le nombre de blocs n'est pas une puissance de deux (33 échantillons = 17
blocs, le cas de **tout composant** `grain + 1`) : les niveaux étaient écrits à la moitié de leur pas, la boîte d'un corps était écartée là où le
sol est. **Correction transitoire** : n'écrire en place que les champs à puissance de deux, refaire les autres (`7ef5de9028`). **Correction
retenue** : épingler Jolt sur sa branche amont, 107 commits après la v5.6.0 ; contrepartie : un fichier de physique cuit avec l'ancienne version est
refusé par son nom (`PHYSICS_FORMAT`, recompiler) et les clefs de cache de la physique changent (`0a8e58cfba`).

### D-9. Un corps au repos tombe quand le sol monte
Mesuré : un corps sur une pente de 0,3 tombait à −19,65 m, le personnage se retrouvait à −1,44 m dans le sol relevé. **Cause** : le repos était
jugé contre l'échantillon le plus haut des quads autour du corps, hors de sa boîte, et la boîte de rassemblement ne contenait que les échantillons
écrits, pas le quad d'à côté. **Correction** : rassembler avant l'écriture les corps au-dessus du sol changé (échantillons écrits et un quad autour)
avec ce que l'écriture élève sous eux ; les remonter après, le personnage aussi ; réveiller ceux-là seuls (avant : tous ceux du composant entier et
d'un mètre autour).

### D-10. Trous : rayons, roues, personnage, friction
Un rayon doit toucher les deux faces des triangles d'un maillage ou d'un champ, comme avant les trous (`95ca189c98`). Les roues d'un véhicule
passent les trous (`b28f08875d`), de même que la prévision d'impact d'un ragdoll (`678229d4bb`). Un champ de moins de 3 échantillons de côté, une
hauteur non finie ou un rang de quad sans matière sont refusés par leur nom (`ec2f355bdd`) ; un rang au-delà des matériaux devenait le trou, il est
désormais le dernier matériau. **Friction** : une voiture sur un champ « peint glace » adhérait comme sur sa pierre, le module lisant la matière du
corps seule ; désormais la friction du quad touché (`46c1d0b5ba`, 2026-11-14).

### D-11. Herbe : disparaître, repousser, ne jamais montrer une image vide
Les bandes de garde 1,3 et 1,4 évitent qu'elle pousse tard ou disparaisse trop tôt. À la repousse, les copies d'avant restent dessinées jusqu'à ce que
les neuves existent. Cas corrigés : des copies détruites par la page elle-même restaient jusqu'à 120 images (`5429d38024`) ; un décompte comptait les
détruites (`c221608844`) ; de l'herbe détruite ne repoussait pas à l'écriture du terrain (`44adf5a8fc`) ; une copie sur la diagonale de son quad
prenait la normale de l'autre triangle que celui où sa hauteur est lue (`ff9377c046`) ; une plage d'un autre type levait une `TypeError` brute et un
drapeau d'un autre type valait vrai, d'où le refus de toute option par son nom avant lecture (`d255f47603`). Une variété dont le modèle ne peut plus être
copié est dite une fois sur les avis du monde et laissée de côté, le reste pousse. Une herbe détruite avec son terrain s'arrête aussitôt, module éteint ou non :
ce point a coûté une série de correctifs de cycle de vie (`7fa7f7266d`, `4f6ee45839`).

### D-12. Fondu et coupe par copie : le tronc part avant la couronne
Chaque maillage d'une copie de plusieurs maillages était fondu et coupé à son propre point. **Correction** : chaque ligne porte le centre de la boîte de
toute la copie ; la coupe de la caméra, les candidats des ombres du soleil et la coupe de la trace de scène mesurent la distance à ce seul point ; les
groupes de l'arbre de placements portent ces points dans leurs boîtes (`4f0bd0b084`, `ae181b7ecb`, `47f8af2717`). Au-delà du dernier groupe de fondu, les
copies d'une nouvelle paire de distances ne se fondaient pas et **sautaient sans le dire** ; la console le dit désormais une fois (`5dec1f1142`).
Exigence de coût : un monde sans copie ne paie rien (programmes identiques), les variantes sont choisies par monde et compilées hors image.

### D-13. Coût des ombres de la végétation
`castShadow` écrit sur 8 000 placements fait des images de plus d'une seconde : l'éditeur laisse l'ombre et la collision au modèle et ne les règle plus par
placement ; l'ombre d'une variété d'herbe reste « à faire ». Un placement sans ombre comptait ses horloges de tramage parmi celles des projecteurs : le vent
sur du feuillage sans ombre tournait une lampe lointaine à chaque image et gardait une vue immobile dessinée pour rien (`d21bf9ed9f`). Des **dents d'ombre** le
long des arêtes du terrain venaient d'un biais de réception qui suivait la normale lisse ; il suit le plan de son propre triangle (`50cc939e83`, 2026-10-01).

### D-14. Mémoire et nombre d'instances dans l'éditeur
Chaque placement est un objet JavaScript : 100 000 placements partageant tout tombent à 12 images par seconde (+1,6 Go), 20 000 tiennent 60 images par seconde
mais pèsent 2,4 Go, 5 000 tiennent 0,6 Go. **Correction** : plafond de 5 000 placements vivants, les plus proches d'abord, la dernière cellule éclaircie ; le
million d'instances tient dans la scène et se peint sans attente, mais n'est pas dessiné entier. Des milliers de placements demandés d'un coup tenaient la page
des secondes : deux cellules à la fois. Un avertissement dit une fois combien d'instances dépassent le plafond. Le premier lot d'ADS plafonnait la dispersion à
4 000 poses ; ce plafond est parti.

### D-15. Dispersion : un plancher d'espacement et des points indépendants
Un espacement de 1e-3 m faisait parcourir à une cellule de 256 m 65 milliards de cases et **bloquait le fil du rendu** : plancher de 0,1 m (un document écrit
avant peut encore le contenir, la fonction se borne elle-même). Un tirage séquentiel décalait tous les points suivants quand un voisin était reconstruit :
chaque point tire d'un hachage (graine, cellule, voie).

### D-16. Éclaircissement, densité, formes de terrain
Une cellule éclaircie dont les instances sont rangées en rangs laissait des bandes : pas premier de 7 919 pour répartir les premiers modèles. Le moteur éclaircit seulement (`foliageDensityScale` borné à
[0, 1]) mais le multiplicateur de l'herbe n'est pas borné : l'éditeur épaissit l'herbe au-delà de 1 et l'éclaircit en dessous (`a39054f1`). Le moteur exige `composants · grain + 1` et un seul grain :
un autre relief se complète en trous ou l'éditeur cherche un grain qui divise ; le graphe du sol ne se construit qu'une fois un terrain là, et les couches se fixent à la création.

### D-17. Cycle de vie des modules
Éteindre `terrain` ou `foliage` pendant un chargement en vol, une lecture de surface, une relecture de scène ou la fermeture d'un monde a produit une cinquantaine de
correctifs entre le 2026-11-15 et le 2026-11-16 (`6f6d2158a9` et la série #1527) : terrain « déclaré » qui garde la scène analysée, écouteurs de streaming qui lèvent,
refus qui nomment qui a éteint, requêtes instantanées sur un monde fermé. C'est la difficulté la plus bruyante de la semaine, et elle porte sur l'architecture de
modules, pas sur le terrain.

### D-18. Végétation lointaine d'un HLOD qui disparaît
Voir l'étude géométrie et LOD (D-4 : murs fins, feuillage qui s'amincit) : des milliers de petites parties fermées sans arête commune, chacune sous l'erreur d'un
niveau grossier, ne peuvent que disparaître ; réglage `shapePreservation` et briques voxélisées de 4³ (`4278187694`, 2026-10-20).

### D-19. Ouvert à la date de lecture
Le terrain est de la géométrie dynamique : ni champ de distance ni triangles tracés, donc **pas d'éclairage indirect** sur lui (non vu à l'écran, dit l'éditeur) ;
ses ombres et son cas dans le cache virtuel [à vérifier]. Pas de hauteur par couche pour le mélange par hauteur ; `surfaceAt` ne donne pas le poids de la couche ;
pas de décalage horizontal dans la collision ; pas de couches réglables après création ; herbe sur le processeur ; pas de promesse « tout est construit » ;
l'impact d'un rayon ne nomme ni le terrain ni son quad.

## 8. Origine des choix

Règle (DEC-037, DEC-071, `docs/regles/11-trillion3d.md`) : chaque élément tombe dans une de trois classes. (1) Ce que le code, un commit ou un audit dit venir de l'app de référence **ne se reprend pas**
(8.2). (2) Ce dont rien ne dit l'origine est un **indice permis**, point de départ possible, à mesurer avant tout usage (T3D-9) (8.3). (3) Ce que le mainteneur a réglé, mesuré ou
corrigé est une **notion à peser** dans le design (T3D-2) (8.1). Le code l'avoue : des commentaires et des commits disent « comme la référence ». Ce classement est celui de l'étude,
fait à partir de ces aveux ; seul le mainteneur peut le confirmer.

### 8.1 Notions du mainteneur : réglé, mesuré ou corrigé par lui (à peser)

ADS est une autre application du mainteneur : ce qu'il en vient (la dispersion, la forme des calques de relief) est rangé ici, comme sa charte visuelle dans l'étude de l'interface ; rien dans le code lu ne l'attribue à un tiers.

| Élément | Preuve |
|---|---|
| Niveau choisi sous `pixelError`, niveau par vue, un maillage au niveau le plus fin demandé (la marge de 10 % est en 8.3) | `lod.ts`, commits du 2026-11-10 |
| Changement de niveau différé jusqu'à la résidence des pages ; deux niveaux par côté pendant un changement ; niveau plus fin gardé d'avance | `switching.ts`, `seats.ts` |
| Jointure au bit près, coin en normale de niveau 0, réeffondrement après écriture | `363e9dfea1` |
| Construction par tranches de 2 ms, plus proche d'abord, plus grossier en premier, jamais une image bloquée | `builds.ts` |
| Écriture en place, envoi de la seule région, remesure des seules erreurs touchées | `edits.ts`, mesures |
| Collision : marge de 64 m, 16 bits, décision avant écriture, remontée des corps, réveil sélectif, friction du quad touché | `e748d4aa03`, `4d6a920848`, `46c1d0b5ba` |
| Herbe : une pièce par variété et composant, copies d'avant gardées dessinées, 64 pièces regardées par image, zéro allocation | `grassField.ts`, mesures |
| Un seul centre pour fondu, coupe et ombres d'une copie ; variantes de programme par monde, un monde sans copie inchangé | `ae181b7ecb`, `4f0bd0b084` |
| Fenêtre de calme de 0,5 s qui remet une géométrie dynamique en statique | `aef7b9d7e1` |
| Cellules de 32 m ; réécriture des cellules touchées ; flottants empaquetés ; éclaircissement par pas premier (le plafond de 5 000 placements est une limite du navigateur : D-14, EX-16, il reste à l'export, T3D-3) | éditeur, audit de végétation |
| Dispersion d'ADS : hachage par cellule, plancher d'espacement, masque de 256 × 256 | éditeur |
| Une image de poids par terrain enregistrée en fin de trait ; module éteint = scène sans paysage, document intact | éditeur |
| Correction de `lockXZ` (« fait ce qu'il dit ») là où la référence retombe sur un autre mode | `audit-vegetation.md` |

### 8.2 Ce qui vient de l'app de référence : ne se reprend pas

DEC-071 : rien de ce que Trillion3D tient de l'app de référence n'entre dans Trillion3D Desktop, ni par ses noms, ni par ses
valeurs, ni par son architecture, ni par son code. Cette section ne rassemble que ce dont un commentaire, un commit ou un audit établit l'origine ; une origine « à établir » n'est
pas traitée comme venue de l'app de référence : elle est en 8.3. « On ne copie pas : on s'inspire et on fait mieux » (DEC-069 : l'app de référence est le minimum à dépasser). Le « moteur tiers
de référence » des lignes ci-dessous est l'app de référence.

| Élément | Aveu dans le code | Traitement |
|---|---|---|
| Composants de 2ⁿ quads, liste de niveaux `2^L`, effondrement de l'arête fine sur la grille grossière | documentation du terrain : « l'effondrement de la référence » | ne se reprend pas : principe à concevoir de nouveau ; le natif a mieux (maillages shaders, clusters) |
| Modes de mélange `weight`, `height`, `alpha`, formule du mélange par hauteur, couche dominante, poids minimal | commit `3318ea89bf` : « comme le mélange de couches de la référence » | ne se reprend pas : ni le nom ni le mécanisme |
| Grains 16 à 256, jamais de rééchantillonnage | « comme les tailles de composant de la référence » | ne se reprend pas |
| Herbe par type et par variété : champs, densité par 100 m², grille jitterée ou Halton, bandes de garde 1,3 et 1,4, plage de densité permise, bornes, ordre des tirages | `grassOptions.ts`, `f6e6dc2f21` | ni le nom, ni les champs, ni les bornes, ni l'ordre ne se reprennent ; les mesures de coût, elles, sont du mainteneur |
| Nombre aléatoire par copie, fondu début-fin, centre de boîte comme point de mesure, invalidation du cache d'ombres, groupes de fondu | `24dac0fb9a`, `354684714a` | l'architecture ne se reprend pas ; les corrections du mainteneur (un seul centre, variantes par monde, 8.1) sont des notions à peser (EX-12, EX-13) |
| Qualité du feuillage 0, 0,4, 0,8 et plafond [0, 1] | `foliageOptions.ts` : « les valeurs de la référence » | ne se reprennent pas ; la valeur de Desktop se mesure (DEC-037) |
| Valeurs par défaut du feuillage : densité 100, rayon 0, pente (0, 45), altitude ± 262 144 cm, poids 0,5, échelle de collision 0,9, 10 tracés, seuil hors-sol 5 cm, 3 pas, 3 graines, 1 m, tuile 100 m, graine 42, pinceau 2,5 m et 0,5 | `foliageDefaults.ts` : « les valeurs habituelles, centimètres lus comme mètres ÷ 100 » | ne se reprennent pas |
| Mode Feuillage, ses onze outils, filtres, volumes procéduraux et bloquants, simulation d'écosystème, palette, type partagé | `audit-vegetation.md`, ligne à ligne « l'éditeur de référence » | ne se reprend pas ; le comportement se conçoit de nouveau, les mots ne passent pas (T3D-10) |
| Outils du mode Paysage et leurs défauts (seuil 64, 28 passes, pluie 128, charge 0,3, 75 passes, largeur 20 m, côtés 0,4…) | `audit-paysage.md` : « valeurs par défaut de l'éditeur de référence, converties en mètres » | les défauts ne se reprennent pas ; la valeur de Desktop se mesure ; la liste d'outils peut guider le périmètre sans copier |
| Informations de couche (dureté, matière physique, poids minimal) | `landscape.ts` | ne se reprend pas : à concevoir de nouveau |
| **Valeurs par défaut des champs du type de feuillage** (section 5.5) | commentaire du fichier des défauts : « les valeurs habituelles du feuillage, centimètres lus comme mètres ÷ 100 » ; l'audit de l'éditeur compare le mode Feuillage à « l'éditeur de référence » | ne se reprennent pas (elles sont dans la ligne des valeurs ci-dessus) |
| `painting.density`, `painting.radius`, `painting.scaling` (`uniform`, `free`, `lockXY`, `lockXZ`, `lockYZ`), `instance.cullDistance` | le commentaire du fichier des défauts écrit le nom d'origine du champ, avec sa majuscule, à côté de sa valeur | **noms établis du tiers** : ne se reprennent pas ; défauts 100, 0, `uniform`, (0, 0) idem |
| Champs de la **variété d'herbe** (section 5.7) : `density`, `useGrid`, `placementJitter`, `startCullDistance`, `endCullDistance`, `allowedDensityRange`, `scaling`, `scaleX/Y/Z`, `randomRotation`, `alignToSurface`, `castShadow`, `enableDensityScaling` | aveu direct dans le commentaire des options d'herbe : la variété est celle de la référence, ses défauts sont ceux de la référence, ses bandes de garde 1,3 et 1,4 sont « les bandes de garde de la référence », son verrou d'axes vient du mode de verrouillage de la référence | ne se reprennent pas |
| `instance.enableDensityScaling` | la mise à l'échelle suit le groupe de qualité `foliage`, dont le commentaire dit qu'il reprend celui de la référence | ne se reprend pas |
| Le mot « landscape » (mode, module, blocs du document, actions) et les réglages du mode | `audit-paysage.md` compare « le mode Landscape de l'éditeur de référence » fonction par fonction, dossier du source de l'app de référence à l'appui ; `ReliefLayer` est l'héritage d'ADS (8.1), mais le mot et le mode viennent du tiers | ne se reprend pas (T3D-10) ; Desktop nomme son terrain lui-même |

### 8.3 Origine à établir : des indices permis (T3D-9) [à vérifier]

Rien, ni commentaire ni commit ni audit, n'attribue ces éléments à l'app de référence ; ils ne sont pas non plus établis du mainteneur. Ce sont des **indices**, points de départ possibles, à
mesurer sur la machine de référence avant tout usage ; ils ne se traitent pas comme venus de l'app de référence.

- Herbe de l'éditeur : 4 cellules par image, pas de 8 m, portée 200 m (sans mention de provenance, sans doute de l'éditeur).
- Marge de 10 % du niveau de détail d'un terrain (hystérésis) : relu dans `lod.ts` et la documentation du moteur, rien ne la rapporte à l'app de référence ; le mainteneur l'a réutilisée pour le niveau de
  détail des ombres sous pression (commit `3617c9eee8`, qui la présente comme la marge qu'un niveau de terrain garde). Un indice, que D-2 mentionne et qu'EX-2 reprend comme tel.
- Budget de 2 ms du fil principal.
- 16 bits du champ de hauteurs : « le maximum de Jolt, et celui de la référence » : double provenance, la contrainte venant de la bibliothèque de physique.
- Noms de champs du type de feuillage hors ceux de 8.2 : `painting.scaleX/Y/Z`, `painting.densityAdjustmentFactor` ; `placement.zOffset`, `alignToNormal`, `alignMaxAngle`, `randomYaw`,
  `randomPitchAngle`, `groundSlopeAngle`, `height`, `landscapeLayers`, `exclusionLandscapeLayers`, `minimumLayerWeight`, `collisionWithWorld`, `collisionScale`, `averageNormal`,
  `averageNormalSingleComponent`, `averageNormalSampleCount` ; les champs `procedural.*` (`collisionRadius`, `shadeRadius`, `numSteps`, `seedsPerStep`, `initialSeedDensity`,
  `averageSpreadDistance`, `spreadVariance`, `distributionSeed`, `maxInitialSeedOffset`, `canGrowInShade`, `spawnsInShade`, `maxInitialAge`, `maxAge`, `overlapPriority`, `proceduralScale`,
  `scaleCurve`, `densityFalloff`). Aucun commentaire ne les attribue, alors que leurs **valeurs par défaut** sont des valeurs du tiers (8.2) : les noms sont des indices, les défauts ne se
  reprennent pas. L'audit de l'éditeur rapporte la simulation d'écosystème à celle de l'éditeur de référence : le comportement est en 8.2, seuls les noms sont ici.
- Champs des règles d'une dispersion (section 5.6) : `density`, `spacing`, `minScale`, `maxScale`, `randomRotation`, `randomTilt`, `slopeAlign`, `altitudeMin/Max`, `slopeMin/Max`,
  `waterDistance`, `roadDistance`, graine. Aucun aveu ; la dispersion est celle d'ADS (8.1), noms génériques, propres à l'éditeur selon toute apparence. Valeurs : indices à mesurer.

## 9. Web ou natif

| Tient au navigateur | Ce que le natif fait de mieux |
|---|---|
| Maillages construits sur le fil principal, 2 ms par image, par lignes | Construction sur des fils de travail, mémoire partagée, aucun budget de fil principal ; niveaux lus depuis un fichier cuit |
| Un maillage dynamique par niveau gardé, mis à jour par envoi d'octets (176 Ko, 3,9 ms l'image pour un coup) | Mise à jour par calcul GPU ou mémoire partagée |
| Chaque placement de l'éditeur est un objet JS : 20 000 = 2,4 Go, plafond de 5 000 | Une instance est une ligne de tampon : un million est une question de mémoire GPU |
| Pages servies par adresses d'objets : 500 `Blob` par seconde, des minutes de fil principal (D-4) | Aucune adresse, lecture directe |
| Herbe générée sur le processeur, cellule par cellule | Génération sur le GPU d'après le poids de la couche (« manque » nommé par le mainteneur) |
| Collision par worker et mots emballés (34 Mo pour 64 composants) | Une seule représentation en mémoire partagée |
| Jolt en WebAssembly : 16 bits, plage finie | Jolt natif : quantification choisie, fils. L'erreur de D-8 est celle de la bibliothèque, pas du navigateur : elle concerne le natif s'il emploie la même bibliothèque (T3D-4) |
| Neuf tampons de stockage par étage non garantis : variante de repli de la coupe des ombres | Limites plus larges, plus de variante de repli |
| Un seul appareil WebGPU par monde, pas de seconde file | Plusieurs files GPU : construire pendant le dessin |

Ce que le natif ne change pas : la règle de niveau sous le pixel, la jointure au bit près, le changement de niveau différé jusqu'à la résidence, la remontée des corps après
une écriture, les bandes de garde de l'herbe, les difficultés de cycle de vie.

## 10. Propositions et questions pour Trillion3D Desktop

Ces exigences s'ajoutent à celles des études géométrie et LOD et niveaux de rendu. Elles ne disent pas comment faire. Ce sont des propositions de l'agent lecteur, que le design pèse ; les valeurs de Trillion3D d'origine à établir sont des indices, à mesurer en natif (T3D-9) ; ce que le mainteneur a réglé est une notion à peser (T3D-2) ; rien de la section 8.2 n'est demandé.

### 10.1 Exigences

| Id | Exigence |
|---|---|
| EX-1 | Proposition : un terrain est découpé en parties chargeables séparément, dessinables à plusieurs niveaux de détail, avec écritures par région sans reconstruction totale. |
| EX-2 | Proposition : le niveau de détail d'un terrain se choisit sur l'erreur en pixels, par vue, avec une hystérésis mesurée, jamais sur une distance seule. Dans Trillion3D : erreur de 1 pixel, hystérésis de 10 % ; indices, à mesurer en natif (T3D-9). |
| EX-3 | Proposition : deux parties de niveaux différents ne laissent aucune fissure ni couture d'ombrage, y compris pendant un changement de niveau et après une écriture au bord ; un test couvre chaque combinaison de niveaux (D-1). |
| EX-4 | Proposition : un changement de niveau ne montre jamais un trou ni l'absence de la partie : l'ancien reste dessiné jusqu'à la résidence du nouveau (D-2). |
| EX-5 | Proposition : la construction d'un terrain ne bloque jamais une image ; à peser : tranche de temps bornée, ordre (invisible d'abord, plus proche d'abord), convergence après un saut de caméra. Les 2 ms de Trillion3D tiennent au fil principal du navigateur (section 9). |
| EX-6 | Proposition : le coût d'une écriture de hauteurs, de poids, de trous ou de décalages est proportionnel à la région écrite. Dans Trillion3D : 21 × 21 en 0,06 ms côté données ; indice, à mesurer en natif (T3D-9). |
| EX-7 | À peser : le besoin de mélanger des couches de matière sur un terrain, avec une normalisation décidée et testée. La forme (modes de mélange, formule par hauteur, couche dominante) et le nombre de couches de Trillion3D (16 ; 4 dans l'éditeur) sont rapportés au moteur tiers (8.2) et ne se reprennent pas ; le nombre de couches est la question Q-5. |
| EX-8 | Proposition : la collision d'un terrain se met à jour sur place ; une écriture qui élève le sol remonte les corps et le personnage au-dessus, ne réveille que ceux-ci, n'en laisse traverser aucun ; test de non-régression sur une pente (0,3 dans Trillion3D) (D-7 à D-9). |
| EX-9 | Proposition : un trou est ignoré par les rayons, les roues, le personnage et les contacts, mais rencontré par les lancers de formes ; la friction d'une roue vient du quad touché (D-10). |
| EX-10 | À peser : une matière physique par couche et par composant ; une requête de surface dit la couche, son poids et la matière, et rien hors du terrain. Les informations de couche de Trillion3D sont de nom et d'idée du tiers (8.2) : ne se reprennent pas, à concevoir de nouveau. |
| EX-11 | À peser : le streaming d'un terrain et celui du monde découpé partagent un mécanisme de sources, avec une marge de déchargement. |
| EX-12 | Proposition : une copie de végétation a un nombre aléatoire stable et un point de mesure unique pour la coupe, le fondu et les ombres de toutes ses parties (D-12). Le fondu début-fin et le groupe de fondu sont du tiers (8.2) et ne se reprennent pas ; les corrections du mainteneur (un seul centre de mesure) sont des notions à peser. |
| EX-13 | Proposition : un monde sans végétation ne paie rien en programmes ni en enregistrements ; aucune variante ne retient une image. |
| EX-14 | Proposition : l'herbe pousse par pièces autour de l'œil avec bandes de garde, garde l'ancienne pièce dessinée jusqu'à ce que la neuve soit prête, n'alloue rien à l'arrêt ni en mouvement (D-11). Champs, bornes et ordre des tirages de Trillion3D sont du tiers (8.2) et ne se reprennent pas ; ses mesures de coût sont du mainteneur : des notions à peser. |
| EX-15 | Proposition : l'herbe repousse après une écriture du terrain, des poids ou des trous, sans jamais montrer une image sans herbe. |
| EX-16 | À peser : la végétation posée se compte en millions d'instances dessinables ; le plafond de 5 000 de l'éditeur est une limite du navigateur : à l'export web, il se réduit à ce que le web tient (T3D-3), et le moteur natif ne l'a pas ; la mémoire d'une instance est comptée. |
| EX-17 | À peser : le design décide seul s'il y a un groupe de qualité du feuillage et quelle forme il prend, mesuré par la machine. Celui de Trillion3D, ses valeurs et son plafond sont repris de l'app de référence (étude des niveaux de rendu, 8.2) : ils ne se reprennent pas (DEC-037) ; la valeur de Desktop se mesure. |
| EX-18 | Proposition : le placement est déterministe (même graine, même forêt) ; à peser : un hachage par cellule pour qu'un voisin reconstruit ne décale rien, un éclaircissement réparti sur toute la cellule (D-15, D-16). |
| EX-19 | Proposition : chaque difficulté du journal qui concerne le natif (T3D-4) a son test ou son banc : D-1 à D-3, D-6 à D-12 et D-15 à D-19 (D-19 : ouvert à la date de lecture). D-4 (pages servies par adresses d'objets), D-5 (bloc réécrit pendant sa coupe, côté éditeur), D-13 (coût des ombres de placements en objets JavaScript) et D-14 (mémoire des placements dans le navigateur) sont propres au navigateur : sans objet en natif, aucun test du natif. D-8 (erreur de la bibliothèque de physique) n'est pas propre au navigateur : elle a son test. Dans D-13, la partie « dents d'ombre » du terrain (biais de réception) n'est pas propre au web : à garder comme cas de test `[à vérifier]`. |
| EX-20 | À peser : le besoin de peupler une surface par des règles (pente, altitude, couche, poids), des filtres, une sélection d'instances, un remplissage de surface et des zones bloquantes. Le mode Feuillage, ses outils, ses volumes procéduraux et sa simulation d'écosystème sont rapportés au tiers (8.2) : le comportement se conçoit de nouveau, la forme de Trillion3D ne se reprend pas. |
| EX-21 | Proposition : toute action de terrain et de végétation est une commande enregistrée, pilotable par terminal, MCP et UTCP (règle n°3, `docs/regles/09-tout-pilotable.md`). Trillion3D en compte 47 `terrain.` et 28 `foliage.` ; Desktop nomme ses actions lui-même, la correspondance relève de l'export. |
| EX-22 | Proposition : les valeurs de comportement sont des réglages déclarés, avec un défaut. Dans l'éditeur de Trillion3D : cellule de 32 m, cellules par image, pas de déplacement de l'œil, plancher d'espacement de dispersion de 0,1 m ; des valeurs du mainteneur ou d'origine à établir, à mesurer en natif (T3D-9) ; le plafond de placements est une limite du navigateur (EX-16). |
| EX-23 | Proposition : éteindre le terrain ou le feuillage ne touche pas le document ; le retour est intact ; une bascule pendant un chargement en vol ne laisse rien derrière (D-17). |
| EX-24 | Proposition : le document garde le relief (base, retouches par bloc, masques) séparé de la végétation, chaque instance sous un format compact, ouvrable par une scène plus ancienne. Dans Trillion3D : 44 octets par instance ; indice. |
| EX-25 | Proposition : l'export web (T3D-8) dit ce qu'il perdrait : plus de quatre couches de sol, trous, décalages. |

### 10.2 Questions

| Id | Question |
|---|---|
| Q-1 | Quelle taille de composant pour un terrain natif, et le niveau le plus fin reste-t-il un maillage régulier ou devient-il des clusters ? |
| Q-2 | Un terrain reste-t-il de la géométrie dynamique sans champ de distance ni lumière indirecte (état de Trillion3D), ou participe-t-il à l'éclairage ? |
| Q-3 | Comment relier la végétation posée à la partition du monde découpé, cellules et HLOD ? Trillion3D ne le fait pas. |
| Q-4 | L'herbe est-elle générée sur le GPU ? Trillion3D l'a nommé comme manque. |
| Q-5 | Combien de couches de sol, quel mélange par défaut, avec quelle hauteur par couche ? (moteur 16, éditeur 4) |
| Q-6 | Quel vent pour la végétation ? Trillion3D n'a qu'un décalage dans le matériau, une collection de paramètres et un clip d'os. |
| Q-7 | Faut-il des imposteurs de végétation ? Trillion3D n'en a pas lus ; la végétation lointaine est voxélisée dans un HLOD. |
| Q-8 | Les valeurs du groupe de qualité du feuillage sont-elles justes sur la machine de référence ? Un niveau sans aucune végétation est-il acceptable ? |
| Q-9 | La précision de collision (16 bits sur la plage plus 64 m, soit environ 1 mm par 64 m) suffit-elle pour des reliefs de plusieurs kilomètres d'altitude ? |
| Q-10 | Un export web se limite-t-il à quatre couches et sans trous, ou le moteur web les tient-il bien ? |
| Q-11 | Quel nombre d'instances dessinées vise-t-on sur la machine de référence ? (stocké : un million ; dessiné : 5 000) |
| Q-12 | Ombre de la végétation : par copie, par cellule, ou une représentation cachée à distance ? Trillion3D l'a mesurée très chère. |
| Q-13 | Les splines (routes, rivières) sont-elles des données du terrain ou des retouches appliquées ? Trillion3D les redessine entières dans une retouche. |
| Q-14 | Les cellules de végétation du document rejoignent-elles les cellules du monde découpé, pour que l'éditeur et l'exécution partagent un découpage ? |

## 11. Limites de l'étude et sources lues

### 11.1 Limites

- **Aucune spec de lecture de l'app de référence n'existe** pour le terrain ni pour la végétation (ni pour les particules, la navigation, le séquenceur) : la barre à dépasser n'y est pas encore établie. Le mainteneur tranche la place de ces systèmes avec la question O-3 (DEC-051).
- **Rien n'a été exécuté.** Toutes les durées et tailles viennent de la documentation et des messages de commit de Trillion3D, avec leur contexte (Node,
  Chrome sans tête, M2 Max, WebGPU). Les chiffres marqués « calcul de l'étude » sont de simples produits.
- **Âge du code** : le terrain a une semaine, l'herbe six jours, le module `foliage` quelques heures ; les chiffres peuvent changer. Le moteur de terrain de Trillion3D était très récent à la lecture : ses mesures (section 4) et ses valeurs sont des indices, pas des références établies.
- **Documentation en retard sur le code** : les audits de l'éditeur parlent d'un tampon d'instances absent et de trous impossibles. L'éditeur utilise toujours des
  placements chargés un à un [à vérifier : une recherche n'a trouvé aucun usage de `object.instances` dans l'éditeur, pas une lecture exhaustive].
- **Non lus** : les shaders de la coupe et de l'ombre par copie ; le code de physique natif ligne à ligne (terrain, roues, personnage) ; les exemples du site ; les
  composants d'interface des modes Feuillage et Paysage ; la simulation de l'érosion et le lissage de détail par transformée de Fourier ; la cuisson de champ de
  hauteurs au-delà de son en-tête ; les tests du terrain ligne à ligne ; les bancs de `bench/` (non exécutés) ; l'existence d'un outil d'agent pour l'herbe.
- **Vent et imposteurs** : aucun réglage de vent propre à la végétation, aucun mécanisme de billboards trouvé [à vérifier].
- **Ombres et lumière indirecte du terrain** : dites ouvertes ; le cas dans le cache virtuel n'a pas été lu.
- **Classement de la section 8** : fait par l'étude ; le mainteneur le confirme ou le corrige.
- **Écart de documentation** : le champ `grain` d'un relief dit « 64 ou 128 » alors que les composants vont de 16 à 256.

### 11.2 Sources lues

Moteur : les pages `terrain` (moteur et SDK), `instanced-meshes`, `world-position-offset`, `gpu-deformation` (vent), `dynamic-geometry` et `a-partitioned-scene` de `docs/` ; les
fichiers de `sdk-browser/src/modules/terrain/` (niveaux, jointures, streaming, grille, erreurs, constructions, herbe), `sdk-core` (descripteur du terrain, options du feuillage, schéma d'outils),
l'en-tête de la cuisson de champ de hauteurs et deux tests du compilateur. Historique git : environ 286 messages sur le terrain, l'herbe et le feuillage, dont une trentaine de corps complets.

Éditeur : `audit-paysage.md`, `audit-vegetation.md`, `ecarts-moteur.md`, `audit-performances.md`, `architecture.md` ; les modèles `world`, `landscape`, `foliage` et leurs modules ;
les fichiers de dispersion, de relief, de grille de terrain, de matériau, d'herbe, de dessin du feuillage, des valeurs par défaut du feuillage, des réglages de sculpture et la liste des actions
enregistrées ; 38 messages de commit concernés. Études du dépôt Trillion3D Desktop consultées pour éviter les doublons : géométrie et LOD, niveaux de rendu.
