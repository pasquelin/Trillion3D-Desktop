# Résumé pour décider : le calibreur de mires (`docs/design/mires.md`)

Demandé par questionnaire le 2026-12-11 (DEC-312). Le design est en **brouillon** (daté du 2026-12-02 ; l'amendement 1, le calibreur dans l'éditeur, du 2026-12-03). Voir aussi `docs/plan/P2-lots.md`, section « Le calibreur de mires ».

## Ce que ça change pour vous
Vous pourrez **voir et juger le moteur** : de petites scènes d'essai (les « mires »), chacune montrant un seul phénomène (une traînée, une ombre qui tremble, un saut de niveau de détail, une image en retard), avec un verdict vert ou rouge. Cela sert aussi à la vidéo, au film et aux configurateurs : un moteur dont l'image ne traîne ni ne scintille.

## Ce qu'il fait, en cinq phrases
1. Une mire est fabriquée par le programme lui-même, sans fichier, et montre **un** phénomène dont on connaît la bonne image.
2. Elle se regarde (avec deux phrases : ce qu'elle montre, à quoi ressemble une bonne image) et elle juge (verdict vert ou rouge, avec un chiffre).
3. Chaque mire a un **défaut volontaire** qu'on peut allumer : elle doit alors virer au rouge, sinon c'est la mire qui est fausse.
4. Trois façons de juger : compter le travail (même résultat sur toute machine), comparer des images à une image juste, chronométrer en plein écran à la vraie cadence.
5. Dans l'éditeur, le menu `Outils › Débogage` ouvre un onglet **Calibreur** (jusqu'à quatre mires côte à côte, chacune dans son propre petit programme), et tout réglage du moteur se change en direct depuis la fenêtre Réglages.

## Ce que vous verrez une fois codé
- Par temps (A1.3) : **0** le menu et l'onglet, toutes les mires grisées avec ce qu'elles attendent ; **1** l'image d'essai du moteur ; **2** la même image par Metal à côté de la référence ; **3** les premières vraies mires (comptes en direct, qui bougent quand vous changez un réglage) ; **4** les mires de la fenêtre (cadence, latence) en plein écran ; **5** les mires d'image, avec le rendu (P3) et la vue 3D (P3b).
- Fermé, le calibreur ne coûte rien. Si une mire plante, l'éditeur reste ouvert.
- Une série de mires prend votre écran entier, de quelques minutes à une demi-heure.

## Ce qu'il débloque
- **Lots** (§14) : `mires-L1a` (part dès la validation, sur ce qui existe), `mires-L1b`, `mires-L2` (mesures d'image), `mires-L3` (module et contrôle automatique), `mires-L4` (banc), `mires-L5` (repos de la fenêtre), `mires-L6` (cadence), `mires-L7` (latence), puis une mire par famille de l'image (P3 à P10). Côté éditeur : `calibreur-apercu`, temps 0 à 4, avec trois composants à demander avant (volets, image reçue, courbe d'un compte).
- **Éditeur (`editeur.md` §14)** : le pas 7 (`calibreur`) et le pas 3b (`editeur-cadence`, la mire de cadence en plein écran) ; le temps 5 attend le pas 10 et P3b.
- Règle neuve : chaque système du rendu se code **contre sa mire dès son premier lot**, et un lot ne fusionne pas tant que sa mire est rouge. `presentation-L2` (le rythme) ne fusionnerait qu'avec `idle-host` vert.

## En quoi il fait mieux qu'Unreal
- Aucune mesure d'Unreal à refaire pour chaque mire : la comparaison reste aux trois scènes `cmp-*` (C-10, C-11).
- Plusieurs mires côte à côte, chacune dans son programme : deux valeurs d'un même réglage de tout le moteur peuvent se comparer côte à côte, ce que l'éditeur d'Unreal ne peut pas dans un seul processus.
- Chaque geste est une commande (terminal, MCP, UTCP) ; Unreal n'a pas d'appel par nom depuis l'extérieur.
- Tout réglage se voit en marche, même un réglage lu au démarrage (Unreal dit de redémarrer).
- Le défaut volontaire se montre à côté de la bonne image.
- Seuils qui ne font que baisser ; relever un seuil est votre décision seule. Chiffres promis : repos du cœur = **0 calcul, 0 réveil** ; objets relus suivant ce qui bouge, jamais la taille du monde. Rien n'est mesuré encore.

## Les choix qui vous reviennent
1. **À quel moment une série de mires peut-elle occuper votre écran en plein écran ?** Recommandation du design : **(a) à la fin d'une étape, seulement quand vous vous absentez, ou la nuit**. Autres options : (b) seulement à la fin d'un chantier ; (c) quand l'agent qui conduit le juge utile.
2. Tranché sans question, à renverser si vous voulez : pas de refonte de chaque mire dans Unreal ; seul vous relevez un seuil (avec confirmation et numéro de décision).
3. Question A1.13 (garder l'aperçu) : **déjà tranchée** le 2026-12-03 (l'éditeur est gardé).
4. Le design est une **capacité neuve** : il attend votre validation, rien ne part avant.

## Ce qui reste avant de pouvoir valider
- **Conformité** : faite pour le design (deux lectures, 35 écarts traités, 2026-12-02) et pour l'amendement 1 (reprise après sa lecture, 2026-12-03). Pas de relecture depuis l'accord du 2026-12-03.
- **État de l'art sur internet (DEC-313)** : table du §8 faite le 2026-12-02 avec sources (FLIP, ColorVideoVDP, CGVQM, PresentMon, `iai-callgrind`), mais **avant la règle du 2026-12-11** ; revérification sous DEC-313 non faite.
- **Non vérifié** (A1.14) : que `p2-image-d-essai` accepte les réglages, que l'éditeur écrit les fichiers de réglages par `persist`, le coût en mémoire d'un enfant, la bulle des menus du système.
- Une recherche de brevets est prévue avant l'une des mesures d'image.
- Le bloc « Validation » (§16) est vide : il vous revient.
