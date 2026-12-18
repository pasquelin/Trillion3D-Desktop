# ordonnanceur — Partie A — Où le système place un thread selon sa classe (priorité 1)
Index : [ordonnanceur.md](014-bancs-preparatoires-ordonnanceur.md)

## Partie A — Où le système place un thread selon sa classe (priorité 1)

**Question tranchée.** Quelle classe donner aux workers de frame, aux workers de service
et aux travaux de fond pour que (1) le travail de frame tourne sur les cœurs
performance, (2) le travail de service tourne sur les cœurs efficacité sans gêner la
frame ? Et la politique à tourniquet (que l'exposé technique d'Apple « Tune CPU job
scheduling for Apple silicon games » conseille pour des workers de frame) fait-elle mieux
que la classe interactive ? Points 1, 5 et 6 de la liste « À mesurer » de la spec
`core-taches-threads.md` 6.9.

**Méthode sans `unsafe` (le numéro du cœur courant n'a pas d'interface sûre).** On
reconnaît le type de cœur à la vitesse : chaque thread exécute une boucle de calcul
dépendante et calibrée (une chaîne de multiplications-additions flottantes dont chaque
résultat dépend du précédent : sa vitesse suit la fréquence et le cœur, pas la mémoire),
par tranches de 200 µs, et note le nombre d'itérations de chaque tranche.
- Étalonnage, en début de série, par trois méthodes essayées dans cet ordre (amendé le
  2026-11-17 sur l'écart signalé par l'auteur du banc) ; la première qui sépare les deux
  références d'au moins un facteur 1,5 est gardée, et toutes celles essayées sont publiées
  avec leurs vitesses, leur dispersion et la méthode retenue :
  1. un thread seul en classe interactive (référence « performance ») et un thread seul en
     classe arrière-plan (référence « efficacité »), avec la chaîne dépendante ci-dessus ;
  2. les mêmes références avec un **noyau de débit** (des multiplications-additions
     indépendantes tenues en registres, dont la vitesse suit les unités de calcul du cœur,
     pas la seule latence) ;
  3. un étalonnage **saturé** avec ce noyau : autant de threads interactifs que de
     processeurs logiques ; les vitesses des tranches sont coupées en deux groupes (la
     coupure qui laisse le moins de dispersion dans chacun, sur le logarithme de la
     vitesse) ; la médiane du groupe rapide est la référence « performance », celle du
     groupe lent la référence « efficacité » ; la part du groupe lent est publiée.

  Pourquoi : l'hypothèse de départ (« un thread seul en arrière-plan reste sur les cœurs
  efficacité », observations tierces) n'a pas tenu à l'essai à blanc du banc : seul, un tel
  thread a tourné aussi vite qu'un thread interactif (rapport 1,00), et ne s'est séparé
  (rapport de 3,8 à 4,0) que tous cœurs occupés — chiffres indicatif, essai à blanc non publié (branche `lot/P1-prep-ordonnanceur`, commit `79544ad`). D'où une **hypothèse tirée
  de l'essai à blanc, à confirmer par la partie A** : le système ne placerait un thread sur
  un cœur lent que si la machine est occupée. Aucun de ces chiffres ne fonde une règle ; ils
  ne justifient que l'ordre des trois méthodes. Le noyau et le nombre de threads saturants sont des réglages du banc ;
  réglés sur « chaîne » et 0, ils rendent la première méthode seule. Si aucune ne sépare,
  la partie A s'arrête et le dit (la méthode ne distingue pas les cœurs), et le repli
  s'applique.
- Chaque tranche est classée « performance » ou « efficacité » par la référence la plus
  proche.

**Charges.** N threads identiques, N ∈ {1, 4, 8, 12, 16}, pendant 10 s après 2 s
d'échauffement, pour chaque mode :

| Mode | Comment |
|------|---------|
| aucune classe posée | thread créé par `std::thread`, rien d'autre |
| interactive (0) | `gdt-cpus` `Highest` |
| interactive (−4) | `gdt-cpus` `AboveNormal` |
| initiée par l'utilisateur | `Normal` |
| défaut | `BelowNormal` |
| utilitaire | `Lowest` |
| arrière-plan | `Background` |
| tourniquet POSIX 47 | `TimeCritical` |
| mélange « moteur » | 8 threads interactifs (frame) + 4 utilitaires (service) en même temps, et la même chose avec 8 interactifs + 4 arrière-plan |

**Ce qui se mesure.** Par mode et par N : part des tranches sur cœur performance (par
thread et en tout), itérations par seconde (médiane et p10 par thread), nombre de
migrations apparentes (changement de type entre deux tranches), et pour le mélange
« moteur » : la vitesse des 8 threads de frame avec et sans les 4 threads de service.
Pour chaque thread, la classe relue par `objc2-foundation` au début et à la fin.

**Règle de décision.**
- Classe des workers de frame : la classe interactive (0), sauf si le tourniquet 47 donne
  **à la fois** une part sur cœur performance au moins égale à N = 8 **et** une vitesse
  p10 par thread meilleure au-delà du bruit, quel que soit le gain (DEC-130) ; même alors, la classe du système
  reste le défaut (réponse du mainteneur à la question 2, DEC-108) : le tourniquet reste un
  réglage de `task.frame_class`, et son chiffre est publié.
- Classe des workers de service : `utilitaire` si, dans le mélange « moteur », la vitesse
  des 8 threads de frame ne baisse pas au-delà du bruit avec les 4 threads de service à
  côté (DEC-130) ; sinon `arrière-plan`, à condition que les threads arrière-plan avancent (au moins
  une tranche par seconde : l'exposé d'Apple prévient qu'ils peuvent ne pas tourner du
  tout pendant longtemps).
- Ce que la classe dit au système : si, en mode `utilitaire` à N = 4, au moins 90 % des
  tranches sont sur cœur efficacité, la classe oriente bien le service sur cette machine ;
  sinon le design l'écrit comme un risque. Le **nombre** de workers de service n'est pas
  décidé ici : c'est une règle sur la topologie (DEC-105, §3.3 du design), que ce banc ne
  change pas.
- Processus bridé (cas A5 ci-dessous) : si les threads relisent toujours « interactive »
  alors que leur vitesse tombe à celle des cœurs efficacité, le design ajoute la détection
  du bridage aux faits qu'il lit ; sinon la relecture de classe suffit à le voir.
- **Repli si dans le bruit ou méthode inopérante** : interactive (0) pour la frame,
  utilitaire pour le service (documentation d'Apple : classe interactive pour le travail
  que l'utilisateur attend, utilitaire pour l'équilibre vitesse et énergie) ; pour le
  processus bridé, la relecture de classe seule.

**A5 — processus bridé (ajout après la relecture de conformité).** La spec 6.9 dit que le
système peut borner un processus entier (plafond de classe d'un processus en arrière-plan),
et qu'une classe ne dépasse pas les limites posées au processus. On relance le mélange
« moteur » (8 interactifs + 4 utilitaires) avec le processus du banc lancé sous un plafond
posé par la commande du système `taskpolicy` (options d'arrière-plan et de classe
utilitaire, une série chacune). On mesure, pour chaque thread : la classe relue au début et
à la fin, la part des tranches sur cœur performance, la vitesse p10. La commande est
publiée dans la fiche.

