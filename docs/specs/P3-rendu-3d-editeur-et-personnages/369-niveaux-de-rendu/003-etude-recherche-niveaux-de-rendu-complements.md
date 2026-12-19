# Étude de recherche — niveaux de rendu : compléments (état de l'art au 2026-12-19)

| | |
|---|---|
| **Sujet** | ce que l'étude `002` n'a pas couvert : le niveau sans plafond, la bascule de niveau sans saccade, les consignes récentes des plateformes, le choix au premier lancement |
| **Spec couverte** | `001-etude-reference.md` (NDR-F9, NDR-F10, EX-11, EX-14, EX-20) ; complète `002-etudes-etude-niveaux-de-rendu.md` |
| **Écrite par** | agent qui écrit la spec (DEC-313, DEC-323) |
| **Date** | 2026-12-19 |
| **Recherches web** | 9 recherches, 2 pages lues en entier (DEC-164) |

## 1. Pourquoi ce complément

L'étude `002` dit elle-même ce qu'elle n'a pas couvert (§8) : le niveau sans plafond (NDR-F9, EX-14), et la preuve qu'un changement de niveau ne coupe pas d'image. Ce complément couvre ces deux points. Il relit aussi les consignes publiées en 2025 et 2026 par Microsoft et par Android. Il ne redit rien de `002`.

## 2. Le niveau sans plafond : ce que font les outils de film

| Fait | Source |
|---|---|
| Le rendu de film d'Unreal sépare des échantillons « spatiaux » (rendus accumulés dans un même instant) et « temporels » (instants dans l'obturateur) | R5 |
| Au-delà de 8 échantillons, Epic conseille de couper l'anticrénelage temporel : l'accumulation donne la même qualité sans ses défauts | R5 |
| Une grande définition se rend par tuiles, avec un taux de recouvrement ; des variables de débruitage se changent à la main pour converger sans historique | R5 |
| Blender sépare le nombre d'échantillons de la vue et celui du rendu final ; les ombres à gigue sont toujours actives au rendu final | R6 |

**Ce qu'on en tire (inférence).**

1. Un niveau « sans plafond » n'est pas une colonne de nombres plus grands. C'est la levée des plafonds de temps réel : accumulation, définition interne au-dessus de la sortie, distances sans facteur d'artifice.
2. Le film a ses propres réglages d'échantillons. Ils vivent dans la spec du film (`367`), pas dans le niveau. Le niveau sans plafond donne la **qualité par image** ; le film donne le **nombre d'images accumulées**.
3. Unreal change des variables à la main pour le film (R5) et met tous ses groupes au palier le plus haut, puis les restaure (`001` §4.5). Un film rendu dans un monde à part, avec ses propres valeurs, n'a rien à restaurer.

**Battre Unreal.** Le film rend son monde isolé au niveau sans plafond. Le niveau de l'éditeur ne bouge pas. Aucune variable ne se change à la main. Mesure : aucune valeur de l'éditeur changée après un film (essai) ; écart d'image au rendu de vérité (banc de `367`).

## 3. Changer de niveau sans saccade

| Fait | Source |
|---|---|
| Unreal prépare ses pipelines d'après l'état global, dont les réglages de qualité vidéo : un changement de réglage change l'ensemble des pipelines utiles | R3 |
| Le filtre des variantes à préparer lit les variables de console **courantes** : une variante d'un autre palier n'est pas préparée | R2 |
| Si un dessin part avant la fin de la compilation de son pipeline, il attend : c'est une saccade | R2 |
| Unreal ne permet pas de changer les variables de préparation des pipelines en marche | R2 |
| Repli d'Unreal : retarder l'objet, ou le dessiner avec la matière par défaut pendant la compilation | R2 |
| En 5.7, un défaut connu fait ignorer le cache de pipelines ; la correction est prévue pour 5.8 (source secondaire : réponse d'Epic sur son forum) | R9 |

**Ce qu'on en tire (inférence).** La seule bascule sans saccade prépare **toutes** les valeurs que les niveaux déclarés atteignent, avant la bascule. La spec `013` le fait déjà : son inventaire comprend « toutes les valeurs que les niveaux de rendu atteignent ». Il reste à cette spec de **donner** ces valeurs à l'inventaire, et d'attendre « prêt » avant d'écrire le niveau.

**Battre Unreal.** Mesure : images perdues et pipelines compilés pendant une bascule (banc de bascule) ; cible : zéro et zéro.

## 4. Consignes récentes des plateformes

| Fait | Source |
|---|---|
| Microsoft demande, pour les consoles portables sous Windows, une **détection automatique du matériel** et des réglages appliqués d'après elle ; il fournit un exemple de code | R1 |
| Microsoft demande une bibliothèque de réglages pour le matériel puissant **et** pour le matériel économe | R1 |
| Le magasin de Microsoft affiche une recommandation (« Performance Fit ») quand l'appareil tient 30 images par seconde avec les réglages par défaut ; la cible de test est 1080p30 ou 720p30 sur batterie, au minimum de cadence, pas en moyenne | R1 |
| Android conseille d'ajuster les réglages **un par un**, par petits pas, en commençant par les plus coûteux, plutôt que des sauts de préréglage | R4 |
| Android conseille une option claire qui coupe l'adaptation, et des essais de 15 minutes au moins pour voir la chaleur stabilisée | R4 |
| Android signale que les plages par défaut d'un moteur peuvent faire tomber la distance de vue trop bas quand l'appareil chauffe | R4 |

**Ce qu'on en tire (inférence).**

1. Le départ par faits lus (DEC-363) suit la consigne de Microsoft. Notre table de politique est cette « bibliothèque de réglages ».
2. Le critère « minimum de cadence, pas moyenne » donne la mesure du banc de départ : la part d'images hors budget, pas la cadence moyenne.
3. L'adaptation par petits pas, dans les bornes d'un niveau, suit la consigne d'Android. Elle doit avoir une option pour la couper.
4. Chaque groupe déclare la **borne basse** de son adaptation. Une distance de vue ne tombe jamais sous la valeur du niveau d'en dessous.
5. Les bancs de chaleur durent au moins 15 minutes.

## 5. Le choix au premier lancement

| Fait | Source |
|---|---|
| Un guide de développeur conseille de faire la détection une fois, au premier lancement, d'enregistrer le résultat, et de le refaire quand une version des réglages change ; le choix du joueur n'est jamais écrasé (source secondaire) | R7 |
| Un jeu récent de grande taille prend un peu moins de 8 Go de mémoire vidéo au préréglage maximal ; la presse conseille le préréglage « haut » aux cartes de 8 Go (source secondaire) | R8 |

**Ce qu'on en tire (inférence).** La règle du départ est une fonction pure des faits. Elle ne se « refait » pas : elle se **réévalue**, et son résultat ne change que si les faits changent ou si la table change de version. Le choix du joueur, écrit dans sa source, l'emporte toujours. La mémoire vidéo reste le premier critère (déjà dans `002` §3.1).

## 6. Recommandations de ce complément

| Point | Recommandation | Preuve |
|---|---|---|
| Niveau sans plafond | il lève les plafonds de temps réel (définition interne au-delà de la sortie, distances, budgets) ; le nombre d'échantillons reste au film | R5, R6 ; `032` §3.37 (fraction jusqu'à 2) |
| Film | monde isolé au niveau sans plafond, rien à restaurer | R5 ; `001` §4.5 |
| Bascule | toutes les valeurs des niveaux déclarés dans l'inventaire de `013` ; bascule quand tout est prêt | R2, R3 |
| Départ | faits lus, table de politique ; mesure au minimum de cadence | R1 |
| Adaptation | petits pas, un groupe à la fois, bornes basses par groupe, option pour la couper, essais longs | R4 |
| Rechoix | réévaluation de la règle ; version de la table dans la raison | R7 |

## 6 bis. Mesurer le scintillement d'un pas

| Fait | Source |
|---|---|
| ColorVideoVDP prédit la différence visible entre deux vidéos, en modélisant la vision dans l'espace, le temps et la couleur ; il rend un score en unités de différence juste gênante, une carte des écarts et un « distogramme » des écarts dans le temps | R10 |
| Il ne modélise ni l'éblouissement, ni le regard, ni le mouvement de l'œil | R10 |
| Le code est publié (PyTorch, ligne de commande) | R10 |

**Ce qu'on en tire (inférence).** FLIP compare deux images ; il ne voit pas un changement d'une image à la suivante. Un pas d'adaptation peut scintiller même si chaque image est bonne. ColorVideoVDP sur la séquence autour d'un pas le mesure. C'est un **outil externe du banc** : il n'entre jamais dans le moteur ; sa licence se vérifie avant usage (non vérifiée ici).

## 7. Ce qui n'est pas vérifié

- Les noms et les défauts du graphe de rendu de film d'Unreal dans ses versions récentes : la page lue (R5) décrit la file de rendu de film, pas le graphe.
- La date exacte de la page de Microsoft (version de la documentation : `gdk-2610`).
- Les chiffres de mémoire de R8 : presse, pas une mesure à nous.
- La licence du code de ColorVideoVDP (R10) ; la façon dont il traite le scintillement en particulier.
- Les brevets cités par `002` §3.8 : leur lecture complète par une personne qualifiée reste à faire.

## 8. Sources

Date de consultation : 2026-12-19. « sec. » : source secondaire.

| N° | Source | Lien |
|---|---|---|
| R1 | Microsoft, performance des consoles portables sous Windows (GDK, version 2610) | https://learn.microsoft.com/en-us/gaming/gdk/docs/gdk-dev/pc-dev/handheld/handheld-performance |
| R2 | Epic, préparation des pipelines | https://dev.epicgames.com/documentation/en-us/unreal-engine/pso-precaching-for-unreal-engine |
| R3 | Epic, blog technique sur les saccades de nuanceurs | https://www.unrealengine.com/en-US/tech-blog/game-engines-and-shader-stuttering-unreal-engines-solution-to-the-problem |
| R4 | Android, bonnes pratiques de l'ADPF (cadre de performance dynamique) | https://developer.android.com/games/optimize/adpf/best-practices-adpf |
| R5 | Epic, qualité d'image du rendu de film | https://dev.epicgames.com/documentation/en-us/unreal-engine/cinematic-rendering-image-quality-settings-in-unreal-engine |
| R6 | Blender, échantillonnage d'EEVEE | https://docs.blender.org/manual/id/4.2/render/eevee/render_settings/sampling.html |
| R7 | Bugnet, mode dégradé pour petits appareils (sec.) | https://bugnet.io/blog/how-to-implement-graceful-degradation-mode-for-low-end-devices |
| R8 | PCGamesN, réglages d'un jeu de 2025 (sec.) | https://www.pcgamesn.com/assassins-creed-shadows/best-settings |
| R9 | Forum d'Epic, cache de pipelines en 5.7 (sec.) | https://forums.unrealengine.com/t/ue-5-7-pso-cache-hash-mismatch-pso-from-the-cache-was-not-found/2678174 |
| R10 | Mantiuk, Hanji, Ashraf, Asano, Chapiro, ColorVideoVDP, SIGGRAPH 2024, ACM TOG, DOI 10.1145/3658144 | https://arxiv.org/abs/2401.11485 ; https://github.com/gfxdisp/ColorVideoVDP |
