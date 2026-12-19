# Spec — Tracé de chemins : ce que fait l'app de référence (traceur de la vue, film, débruiteurs spatial et temporel)

| | |
|---|---|
| **Chantier** | P10 (sujet neuf, vu à la relecture de la spec 367 ; T-RND-18, T-FILM-5, T-FILM-6, T-RND-28) |
| **Statut** | BROUILLON |
| **Version de l'app de référence lue** | 5.8 |
| **Date** | 2026-12-19 (DEC-069, DEC-075, DEC-149, DEC-182, DEC-323 appliquées) |
| **Modules de l'app de référence parcourus** | le module de rendu (traceur de chemins, débruitage spatial et temporel), le module moteur (réglages du volume de post-traitement), la couche Metal, la table des plateformes, quatre greffons de débruitage |
| **Spec associée** | `003-trace-de-chemins-sommaire-et-validation.md` (ce dossier) |

Cette étude dit ce que voit et obtient la personne. Elle ne reprend ni code, ni nom de classe, ni nom de
variable. La trace des fichiers lus est dans `.ue-ref/lecture/trace-de-chemins.md` (hors du dépôt).
« Unreal » nomme l'app de référence : le chiffre à battre, jamais un modèle (DEC-069, DEC-323). Ce que je
n'ai pas vu dans le source porte `[à vérifier]`. Je n'ai rien mesuré.

## 1. Périmètre

Inclus :
- le traceur de chemins d'Unreal, dans la vue de l'éditeur et dans le rendu de film ;
- l'accumulation des échantillons, sa remise à zéro, l'arrêt ;
- l'échantillonnage : suites aléatoires, lumières, ciel, matières, volumes, sous la surface ;
- l'organisation sur la carte : paquets de chemins, tuiles, plusieurs cartes ;
- l'échantillonnage adaptatif ;
- le débruitage spatial et le débruitage temporel, avec leurs quatre greffons ;
- les vues de diagnostic et les réglages ;
- les plateformes où le traceur tourne.

Laissé à d'autres specs :
- l'accumulation du film, la clé d'échantillon, l'obturateur : `367` (validée) ;
- le mode de référence par tramage : `014` §3.19 (validée) ;
- la lumière indirecte temps réel : `370` (P3) et `022` (P10) ;
- les structures d'accélération et l'éclairage global par rayons : `022` (P10, en cours) ;
- la lumière précalculée sur la carte : elle partage le noyau, elle n'est pas lue ici.

## 2. Rôle du système

Le traceur de chemins d'Unreal produit une image « juste » : il suit la lumière par rebonds, sans les
approximations du rendu temps réel. Il sert à trois publics :

1. **L'artiste** compare son éclairage temps réel à une image juste, dans la vue de l'éditeur.
2. **Le film et la publicité** rendent des images finales sans compromis, image par image.
3. **L'industrie** (voiture, architecture) rend des visuels de vente fidèles.

Ses responsabilités :
- tracer des chemins depuis la caméra, rebond par rebond, jusqu'à une limite ;
- échantillonner les lumières, le ciel et les matières, et pondérer les deux techniques ;
- accumuler les échantillons dans une image en flottants 32 bits ;
- remettre l'accumulation à zéro quand la scène ou la vue change ;
- débruiter l'image finale, en espace puis en temps ;
- écrire les passes utiles au débruitage et au compositing.

## 3. Vocabulaire

| Terme public de l'app de référence | Notion neutre | Remarque |
|-----------------|---------------|----------|
| Path Tracer | traceur de chemins | mode de vue et passe de film |
| samples per pixel | échantillons par pixel | arrêt de l'accumulation |
| max bounces | rebonds au plus | limite dure |
| max path intensity | plafond de luminance d'un chemin | coupe les lucioles, au prix d'un biais |
| MIS | pondération de plusieurs techniques | lumière, matière ou les deux |
| light grid | grille de lumières en 2D | tri des lumières utiles |
| path compaction | compactage des chemins vivants | regroupe les chemins encore actifs |
| Shader Execution Reordering | tri des rayons par matière, fait par la carte | là où la carte le porte |
| adaptive sampling | échantillonnage adaptatif | arrête les pixels déjà justes |
| denoiser | débruiteur | spatial ou temporel |
| wiper mode | vue partagée par un curseur | traceur d'un côté, rendu temps réel de l'autre |

## 4. Flux de bout en bout

**Flux 1 : l'artiste passe la vue en « tracé de chemins ».**
1. L'artiste choisit le mode dans le menu de la vue. Le moteur construit la scène de rayons.
2. À chaque image, le moteur compare la configuration à celle de l'image d'avant. Toute différence
   remet l'accumulation à zéro.
3. Le noyau trace un échantillon par pixel et par image, par tuiles de 2 048 pixels de côté.
4. Les chemins vivants sont compactés jusqu'au rebond 6. Au-delà, ils restent épars.
5. L'image est la somme divisée par le nombre d'échantillons. Une barre montre l'avancement.
6. Au dernier échantillon (2 048 par défaut), le débruiteur passe **une fois**. Avant, l'image reste bruitée.
7. L'image passe ensuite par la fin d'image normale : exposition, tonalité, sortie.

**Flux 2 : l'artiste bouge un objet.**
1. Une des 39 remises à zéro du moteur se déclenche.
2. Toute l'accumulation repart de zéro, sur tout l'écran.
3. L'image redevient bruitée. Le débruiteur attend de nouveau le dernier échantillon.

**Flux 3 : un plan de film.**
1. La file de rendu de film demande N sous-images par image, pour le flou de mouvement.
2. Le traceur accumule dans la vue. Le film garde son propre état de mouvement.
3. Le débruiteur spatial passe à la fin de chaque image.
4. Le débruiteur temporel, s'il est choisi, prend aussi les images voisines. Il ne sert qu'au film.

## 5. Entrées, sorties, interfaces

| Sens | Quoi | Avec qui | Fréquence | Remarque |
|------|------|----------|-----------|----------|
| entrée | scène de rayons (géométrie, instances) | infrastructure de rayons | à chaque changement | la géométrie virtualisée y entre par une forme fixe, pas par le détail vu à l'écran |
| entrée | matières compilées en « matière de rayons » | compilateur de matières | au chargement et à chaque édition | une permutation par matière et par option |
| entrée | lumières, ciel, brouillard, nuages, atmosphère | scène | à chaque image | l'atmosphère juste et la profondeur de champ juste sont **éteintes** par défaut |
| entrée | réglages du volume de post-traitement | scène | à chaque image | rebonds, échantillons, plafond, débruiteur, composantes |
| sortie | radiance accumulée, albédo, normale, profondeur, vitesse, variance | fin d'image, débruiteurs | à chaque image | flottants 32 bits pour la radiance |
| sortie | image débruitée | fin d'image, film | au dernier échantillon | une seule fois |
| interface | greffon de débruitage spatial | quatre greffons | au dernier échantillon | choisi par son nom |
| interface | greffon de débruitage temporel | un greffon par défaut (NFOR) | au film | « film seulement » par défaut |

## 6. Modèle d'exécution

- Le fil de rendu prépare la configuration et la scène, puis lance le noyau.
- Le noyau tourne par tuiles. Une tuile trop grosse peut dépasser le délai du pilote sous Windows. Un
  réglage vide la file après chaque lancement pour l'éviter.
- Sur plusieurs cartes, chaque carte trace des bandes de lignes. Une passe remet les lignes en ordre.
- Le débruitage tourne à la fin, sur la carte (greffon neuronal) ou sur le processeur (selon le greffon).
- Le film attend la fin de chaque image ; la file de film lit le résultat.

## 7. Mémoire

- Radiance accumulée en quatre flottants 32 bits par pixel, plus l'image d'avant.
- Albédo, normale et variance en plus quand le débruiteur est actif.
- Table d'importance du ciel en flottants 32 bits, gardée d'une image à l'autre.
- Grille de lumières 256 × 256 par défaut, 128 lumières au plus par case.
- Table d'atmosphère 512 × 512 ; carte d'accélération des nuages 512 × 512.
- Table de hachage pour le guidage des chemins : un million d'entrées (mode de diagnostic seulement).
- Le débruiteur neuronal réserve ses tampons à la taille de tuile du modèle.

## 8. Invariants

- `INV-1` L'accumulation se fait en flottants 32 bits.
- `INV-2` Toute différence de configuration remet l'accumulation à zéro (hors film pour la couleur du ciel).
- `INV-3` Le débruiteur passe au dernier échantillon, ou quand on l'allume après l'arrêt.
- `INV-4` Le débruiteur temporel ne sert qu'au film par défaut.
- `INV-5` Le traceur n'existe que là où la plateforme a l'interface de rayons de la carte.

## 9. Cas limites et pièges

- `CL-1` **Bruit jusqu'à la fin.** L'image n'est débruitée qu'au dernier échantillon. À 2 048 échantillons,
  l'artiste regarde du bruit pendant de longues secondes après chaque geste.
- `CL-2` **Tout repart de zéro.** Un paramètre de matière qui change remet tout l'écran à zéro. Un réglage
  permet de l'éviter, au prix d'une image fausse.
- `CL-3` **Plafond de luminance.** Le défaut de 24 coupe les chemins lumineux. L'énergie perdue fausse les
  caustiques et les petites sources fortes. L'image « de référence » est donc biaisée.
- `CL-4` **Caustiques approchées.** Une option, active par défaut, approche les chemins de caustiques pour
  réduire le bruit. Elle change l'image.
- `CL-5` **Atmosphère et profondeur de champ.** La version juste de l'atmosphère est éteinte par défaut.
  La profondeur de champ juste aussi. Le traceur rend alors ces effets autrement que la réalité.
- `CL-6` **Géométrie différente.** La géométrie virtualisée entre dans la scène de rayons par une forme
  fixe `[à vérifier : niveau de détail exact]`. L'image tracée ne voit donc pas les mêmes triangles que
  l'image tramée. La comparaison mélange deux erreurs.
- `CL-7` **Matières simplifiées.** Une option remplace les matières à couches par une forme simplifiée.
  Les autocollants (décals) s'arrêtent au-delà d'une rugosité de 0,15.
- `CL-8` **Lumières cachées.** Les lumières sont invisibles aux rayons de caméra par défaut.
- `CL-9` **Pas de traceur sans rayons matériels.** Une plateforme sans interface de rayons n'a aucun traceur.
  Aucun repli en calcul n'existe.
- `CL-10` **Débruiteur temporel breveté.** Le greffon temporel par défaut suit une méthode publiée par
  Disney et couverte par un brevet actif (voir `002` §6). Le moteur ne peut pas faire pareil.
- `CL-11` **Mouvement estimé.** Le débruiteur temporel estime le mouvement par l'image (flot optique),
  alors que le moteur connaît le mouvement exact des surfaces.
- `CL-12` **Échantillonnage adaptatif expérimental.** Il est éteint par défaut et demande le mode
  « expérimental », qui ajoute des permutations de shaders.

## 10. Coûts observés

| Coût | Nature | Quand | Passe à l'échelle avec |
|------|--------|-------|------------------------|
| permutations de la matière de rayons | travail inutile, compilation | au chargement et à chaque option | nombre de matières × options (noyau, adaptatif, nuages, matière complexe) |
| remise à zéro de tout l'écran | travail inutile | à chaque changement | taille de l'écran × échantillons perdus |
| comparaison de configuration | processeur | à chaque image | nombre de champs |
| débruitage final seul | latence | après le dernier échantillon | échantillons demandés |
| table du ciel recalculée | travail inutile | à chaque changement de couleur du ciel | taille du ciel |
| reconstruction des volumes hétérogènes | travail inutile | à chaque image, par défaut | nombre de volumes |
| bandes de lignes sur plusieurs cartes | copie | à chaque image | nombre de cartes |

## 11. Défauts identifiés

| Id | Défaut | Mécanisme en cause | Conséquence | Réf. D1–D16 | Gravité |
|----|--------|--------------------|-------------|:---:|:---:|
| `TDC-F1` | bruit visible jusqu'au dernier échantillon | débruitage une seule fois, à la fin | l'artiste attend ; la vue est illisible pendant le réglage | D15 | haute |
| `TDC-F2` | toute modification repart de zéro sur tout l'écran | remise à zéro globale, 39 appels | travail jeté ; attente | D16 | haute |
| `TDC-F3` | image de référence biaisée par défaut | plafond de 24, caustiques approchées, atmosphère et profondeur de champ non justes | la référence ne juge pas le temps réel | hors liste | haute |
| `TDC-F4` | géométrie tracée différente de la géométrie tramée | forme fixe de la géométrie virtualisée | comparaison faussée | hors liste | haute |
| `TDC-F5` | pas de traceur sans rayons matériels | aucune traversée en calcul | Android, web et petites cartes sans référence | D15 | moyenne |
| `TDC-F6` | permutations de matières de rayons | une variante par matière et par option | compilation longue ; saccade au premier usage | D6 | moyenne |
| `TDC-F7` | débruiteur temporel breveté et réservé au film | méthode de régression couverte par un brevet ; mode « film seulement » | animation qui scintille dans la vue ; méthode non reprenable | hors liste | moyenne |
| `TDC-F8` | mouvement estimé par l'image | flot optique au lieu des vitesses exactes | traînées sur les surfaces fines | hors liste | moyenne |
| `TDC-F9` | limite de rebonds dure | 32 rebonds, aucune roulette russe réglée par énergie | verre épais et intérieurs sombres sous-éclairés, ou temps perdu | hors liste | basse |
| `TDC-F10` | aucune mesure d'écart intégrée | la vue partagée ne chiffre rien | l'artiste juge à l'œil | hors liste | moyenne |
| `TDC-F11` | délai du pilote évité par des tuiles et des vidages | tuiles de 2 048, vidage de file | moins de recouvrement, réglage à la main | D8 | basse |
| `TDC-F12` | volumes hétérogènes reconstruits à chaque image | défaut « reconstruire » | travail inutile à l'arrêt | D16 | basse |
| `TDC-F13` | composantes de l'image limitées à des interrupteurs | inclure diffus, spéculaire, volume, en direct ou indirect | pas de passes par groupe de lumières ni par chemin | hors liste | basse |

## 12. Comportements discutables à ne pas reproduire

- Le réglage le plus important (échantillons, rebonds, plafond) vit dans le volume de post-traitement. Un
  outil doit lire la scène pour connaître la valeur effective.
- Une valeur « −1 » de console veut dire « suivre le volume ». Deux sources se cachent l'une l'autre.
- Le débruiteur se choisit par un nom de greffon en texte. Un nom faux ne dit rien.
- Les modes rares exigent un interrupteur « expérimental » qui change la compilation des shaders.
- Le film et la vue partagent l'état de la vue ; le film le protège par des cas particuliers.

## 13. Ce que l'app de référence fait bien : la barre à dépasser

- **Fonctions complètes.** Surfaces, verre, sous la surface par marche aléatoire, cheveux, volumes
  hétérogènes, brouillard, atmosphère et nuages en volume, autocollants, fonctions de lumière, lumières
  à surface, ciel échantillonné par importance.
- **Échantillonnage soigné.** Suite de Sobol brouillée d'Owen ; option de bruit réparti sur l'écran ;
  pondération lumière-matière avec compensation du ciel.
- **Organisation sur la carte.** Compactage des chemins, tri des rayons par la carte là où elle le porte,
  lancement indirect.
- **Plusieurs cartes** pour un même rendu.
- **Quatre débruiteurs** au choix : neuronal intégré (modèles spatial et temporel), bibliothèque ouverte
  d'Intel, bibliothèque de NVIDIA, régression spatio-temporelle.
- **Vues de diagnostic** : nombre de lumières, coût, rayons primaires, guidage.
- **Composantes** : diffus, spéculaire, volume, émissif, chacun direct ou indirect.
- **Intégration au film** : flou de mouvement par sous-images, passes, film en plusieurs machines.

## 14. Exigences et questions pour le design

Exigences :
- `EX-1` Couvrir toutes les fonctions du §13, sur toutes les plateformes, avec un repli sans rayons matériels.
- `EX-2` Donner une image juste par défaut : aucun plafond, aucune caustique approchée, atmosphère et
  profondeur de champ justes, en mode référence.
- `EX-3` Tracer la même scène que le rendu temps réel : même géométrie, mêmes matières, mêmes lumières.
- `EX-4` Chiffrer l'écart entre l'image tracée et l'image temps réel, par composante.
- `EX-5` Montrer une image débruitée lisible dès les premiers échantillons, puis l'affiner.
- `EX-6` Ne jamais jeter tout le travail pour un changement : dire ce qui repart et ce qui reste.
- `EX-7` Ne coûter rien quand l'image a convergé et que rien ne change.
- `EX-8` Débruiter en temps sans méthode brevetée, avec le mouvement exact du moteur.
- `EX-9` Ne compiler aucune permutation après le chargement.
- `EX-10` Rester déterministe sur un même appareil, pour le film et l'affinage (`367`).
- `EX-11` Passes par groupe de lumières et par chemin, pour le compositing.
- `EX-12` Tout pilotable, tout réglable, avec une seule source par réglage.

Questions :
- `Q-1` Quel débruiteur spatial par défaut, sous quelle licence, sur quelles plateformes ?
- `Q-2` Comment arrêter l'accumulation : nombre fixe ou erreur atteinte ?
- `Q-3` Qui possède la scène de rayons et la traversée en calcul ?
- `Q-4` Quelle part de l'image peut survivre à un changement ?
- `Q-5` Faut-il un mode spectral ?

## 15. Limites de cette spec

- Le corps des shaders de matière, de lumière et de volume n'a pas été lu.
- La passe de film du traceur, côté greffon, n'a pas été lue : `367` en a fait l'étude.
- Le niveau de détail de la géométrie virtualisée dans la scène de rayons est `[à vérifier]` (spec `021`).
- Les greffons de NVIDIA et d'Intel n'ont été lus que par leur description.
- Rien n'a été lancé ni mesuré.

## 16. Actions et états pilotables

| Action ou état | Nature | Canal dans l'app de référence | Pilotable sans interface graphique ? | Remarque |
|----------------|--------|---------------|:---:|----------|
| passer la vue en tracé de chemins | action | éditeur, console | partiel | mode de vue |
| échantillons, rebonds, plafond, débruiteur | réglage | volume de post-traitement, console | partiel | deux sources, « −1 » |
| débruiteur choisi | réglage | console (nom en texte) | oui | aucun contrôle du nom |
| échantillonnage adaptatif et son seuil | réglage | console | oui | exige le mode expérimental |
| vue partagée | réglage | console | oui | ne chiffre rien |
| avancement de l'accumulation | lecture | barre dans l'image | non | aucune lecture par outil |
| remise à zéro | action | interne | non | aucune commande dédiée |
| rendu de film tracé | action | file de film, script | oui | par le film |
| écart à une image juste | lecture | aucun | non | absent |

**Valeurs figées dans le code ou par défaut qui gênent :** tuile de 2 048 ; compactage jusqu'au rebond 6 ;
plafond de 24 ; 32 rebonds ; 2 048 échantillons ; 128 lumières par case ; 768 pas de marche dans un volume ;
256 rebonds sous la surface ; seuils de rugosité 0,15 et 0,05 pour autocollants et nuages.
