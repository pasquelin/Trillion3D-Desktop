# Design — L'ordonnanceur : topologie, classes de threads, workers, graphe de frame

| | |
|---|---|
| **Chantier** | P1 |
| **Statut** | VALIDÉ |
| **Date** | 2026-11-17 (seconde passe : DEC-105, contestations de l'agent qui conduit le chantier, accord avec `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` ; reprise après la relecture de conformité de `13a337d` : classes ramenées à ce que `gdt-cpus` offre, affinité des threads critiques, installation d'un graphe sans verrou, débordement par poseur, réveils au repos, provenances, essais cités sans chiffre ; tour d'accord final : fin anticipée d'une exécution, enchaînement des nœuds exclusifs sur un même worker, deux graphes par piste, port de fin inscrit une fois, lot de service, forme des réglages, `prepare` et `install` ; les choix marqués `[à mesurer : …]` attendent le banc préparatoire `prep-ordonnanceur` ou le banc annoncé `bench/ordonnanceur` ; puis report des réponses du mainteneur du 2026-11-17 : questions 1 à 4 tranchées comme conseillé, DEC-108 ; 120 pas par seconde par défaut dans `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, DEC-116 ; ce qui a changé est listé au §13 ; le 2026-11-18, DEC-136 (tout est multijoueur par défaut) et sa précision par le mainteneur : rafales de resimulation, troisième graphe d'une piste qui prédit, beaucoup de pistes pour les canaux d'un serveur, travaux du réseau hors de la frame ; aucun mécanisme neuf, §3.22 nouvelle, table en tête du §13 ; puis, le même jour, la relecture de conformité de DEC-136 reprise : rôle `predicting`, file entre deux pistes nommée, état de l'art et techniques ; puis la quatrième relecture de conformité de DEC-136 reprise (marche liée réglée dans le conducteur, dans les deux sens) ; puis la cinquième relecture de conformité de DEC-136 reprise ; puis, le 2026-11-18, la **seconde passe d'amendement** : domaines de cache et de mémoire, cœurs inégaux sous Windows et Linux, conseil de performance, fin de nœud, minuteurs regroupés et travail de fond qui cède à l'énergie, fil « périphérique », classe temps réel du son, version GPU d'une tâche, table des chemins par plateforme (DEC-142, DEC-148, DEC-154, DEC-173, DEC-181, étude du son) ; §3.23 nouvelle, table en tête du §13) ; 2026-11-18, troisième passe d'amendement : panique attrapée par système, cœur du son gardé, écriture de fond sans risque pour l'image, deux versions d'une tâche pour les effets (DEC-185, DEC-202, DEC-204) ; §3.24 nouvelle, table en tête du §13 ; 2026-11-19, quatrième passe d'amendement : écarts de la relecture de cohérence entre `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` corrigés (bande du lot de service, lecture de Q-S2, six nœuds exclusifs, pas refermé, seuils relatifs retirés, rapport entre niveaux mesuré, forme de S5, troisième graphe, règle de B4, noms et renvois) ; table en tête du §13 ; 2026-11-19, préparation de la validation sans les mesures (DEC-223) : chaque point qui attendait une mesure porte « à trancher par la mesure », avec son défaut, son banc et sa règle ; les questions 5 à 7 deviennent des points à trancher ; retrait des boucles interrompues, trois niveaux, fils matériels, `-b` ; table en tête du §13 |
| **Specs d'entrée** | `docs/specs/000-etudes/005-core-taches-threads/etude-reference.md` (dont 6.9, topologie et classes de macOS, relue sur la machine) ; à connaître : `core-boucle-de-frame.md` (graphe d'une frame, pipelining), `core-memoire-conteneurs.md` (arènes de tâche) |
| **Crates concernées** | `t3dd_topology` (couche 0), `t3dd_tasks` (couche 1) |
| **Designs dont celui-ci dépend** | les six autres designs de P1, dans leur état aux commits suivants, avec les points qui touchent ce design : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` `d740c20` (`prepare` et `install`, minuteur de la pression, journal réveillé par l'écrivain), `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` `1773564`, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `d26ac42` (§3.5, §3.8, §3.9, §3.12, §13 ; part de stockage, déplacements dans le plan, propagation étalonnée), `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` `d740c20` (§3.4 à §3.10, §13 ; lot de service en six nœuds S1 à S6, port de fin), `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` `2b6b613` (§3.3, §3.6, §13 ; fait `cpu.occupied_units`, baisse de moyens appliquée tout de suite), `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` `d26ac42` (§3.12, §13) ; les sept designs de P1 sont soumis ensemble, leur accord conduit par l'agent du chantier (tour de clôture) et vérifié par les relectures de conformité ; ce que ce design attend de chacun et ce qu'il leur répond : §13 |

Sources de ce design, lues le 2026-11-17 : la spec ci-dessus ; `docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/001-chantier-coeur.md` en
entier ; les décisions DEC-083, DEC-086, DEC-091 à DEC-105 ; les designs ci-dessus ; le
source des bibliothèques candidates aux versions citées en §10 (registre de Cargo) ; le
source de la bibliothèque standard de la toolchain 1.99.1 (commit `58cf8f9c35`) pour le
sommeil des threads, l'attente active et `available_parallelism` ; la documentation d'Apple,
de Linux, de Windows et les autres sources citées en §8 et §10. Six projets d'essai compilés
hors du dépôt (toolchain 1.99.1, édition 2024, `unsafe_code = "forbid"`) étayent les choix :
un graphe de frame sur des workers à nous (§3.8), la classe d'un thread posée et relue
(§3.4), la règle des nombres de workers jouée sur 22 topologies injectées (§3.3), le prêt
d'une entrée possédée et son retour (§3.7, forme rejetée), et la forme retenue pour le monde
pendant une étape — entrée déplacée, nœuds exclusifs, pas réarmés (§3.7) —, et le graphe d'un
pas de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` dont les nœuds exclusifs s'enchaînent sur un même worker quand rien ne les
sépare, avec la fin anticipée d'un lot (§3.7, essai `chain-essai`). Rien ici ne vient
du source de l'app de référence : les constats sur l'app de référence sont ceux de la spec.


## Parties du document

Le texte de ce design est rangé en parties (texte intact, rien de retiré) ; cet index garde le titre, la table, les sections tenues par les contrôles (§7, §8, §16, Statut) et, pour chaque section déplacée, son titre avec le lien vers sa partie.

| Partie | Lignes | Contenu |
|---|---|---|
| [02-ix-2-exigences-reprises-des-specs.md](002-ordonnanceur-exigences-reprises-des-specs.md) | 55 | 2. Exigences reprises des specs |
| [14-ix-14-decoupage-en-lots.md](015-ordonnanceur-decoupage-en-lots.md) | 28 | 14. Découpage en lots |
| [03-01-p1-3-architecture.md](003-ordonnanceur-architecture.md) | 349 | 3. Architecture … 3.6 Bandes de priorité, files, ordre de prise, vol |
| [03-01-p2-3-7-le-graphe-d-une-etape.md](004-ordonnanceur-le-graphe-d-une-etape.md) | 355 | 3.7 Le graphe d'une étape |
| [03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md) | 409 | 3.8 Le monde pendant une étape : une seule forme pour les trois designs … 3.14 Voies : séquenceur et limiteur, un seul mécanisme |
| [03-02-p2-3-15-suivre-le-materiel-en-marche-de.md](006-ordonnanceur-suivre-le-materiel-en-marche-de.md) | 289 | 3.15 Suivre le matériel en marche (DEC-105, point 3) … 3.22 Le multijoueur par défaut : rafales, troisième graphe, pistes des canaux (DEC-136) |
| [03-03-3-23-seconde-passe-domaines-curs-inega.md](007-ordonnanceur-seconde-passe-domaines-curs-inega.md) | 370 | 3.23 Seconde passe : domaines, cœurs inégaux, énergie, conseils au système, fils de périphérique et du son, versions GPU … 3.24 Troisième passe : panique attrapée par système, cœur du son, écriture de fond, effets (DEC-185, DEC-202, DEC-204) |
| [03-04-3-25-ce-que-les-mesures-de-prep-ordonn.md](008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md) | 424 | 3.25 Ce que les mesures de `prep-ordonnanceur` imposent (commit mesuré `51bdf39`, résultats versés en `6312072`) |
| [04-01-4-api-publique.md](009-ordonnanceur-api-publique.md) | 199 | 4. API publique |
| [09-01-9-surface-de-commande.md](010-ordonnanceur-surface-de-commande.md) | 164 | 9. Surface de commande … Dans l'éditeur |
| [12-01-12-plan-de-tests-et-de-mesures.md](011-ordonnanceur-plan-de-tests-et-de-mesures.md) | 134 | 12. Plan de tests et de mesures |
| [13-01-13-ecarts-risques-questions-ouvertes.md](012-ordonnanceur-ecarts-risques-questions-ouvertes.md) | 154 | 13. Écarts, risques, questions ouvertes … Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où |
| [13-02-p1-reponses-du-mainteneur-2026-11-17-ce.md](013-ordonnanceur-reponses-du-mainteneur-2026-11-17-ce.md) | 434 | Réponses du mainteneur (2026-11-17) : ce qui a changé, et où |
| [13-02-p2-suite-seconde-lecture-de-conformite.md](014-ordonnanceur-suite-seconde-lecture-de-conformite.md) | 119 | suite : Seconde lecture de conformité (0cd5196). Les neuf écarts majeurs de la première |

## 1. Objectifs et non-objectifs

Ce design donne au moteur **un seul ordonnanceur** pour tout le travail CPU, qui **ne
suppose jamais la machine sur laquelle il tourne** (DEC-105) :

- **la topologie** : ce que le processus a le droit d'utiliser (cœurs permis, quotas,
  masques), rangé par niveaux de cœurs avec leur capacité relative quand le système la
  donne, et ses changements en marche ; lisible par commande, remplaçable par une topologie
  donnée pour les tests (`t3dd_topology`) ;
- **les classes de threads** : chaque rôle demande au système une classe de qualité de
  service, jamais une priorité POSIX, et le moteur **relit** ce que le système a pris ;
- **les workers**, en deux familles dont les nombres sont **une règle, pas un nombre** : une
  fonction pure de la topologie (§3.3), rejouée à chaque changement du matériel disponible,
  sans redémarrer (§3.15) ; leurs files à capacité fixe quel que soit le nombre de
  participants (§3.7), le vol de travail, le sommeil sans interrogation périodique ;
- **le graphe d'une étape** : nœuds parallèles et **nœuds exclusifs** (barrières qui
  reçoivent le monde en `&mut`), compilé une fois, exécuté sans allocation, réarmé pas après
  pas sans repasser par le conducteur (§3.7) ;
- **les autres formes de travail**, dans le même ordonnanceur et avec des priorités
  comparables : tâches à charge fixe, voies ordonnées, jalons, minuteurs et tâches de
  service, travaux de fond découpés en pas (que les workers de frame prennent aussi entre
  deux étapes : un écran de chargement a toute la machine), threads attachés et dédiés.

Non-objectifs, et où ils sont traités :

| Ce que ce design ne fait pas | Où |
|------------------------------|-----|
| Quels systèmes composent une étape, leurs accès aux composants, la détection de changement, le stockage du monde | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; ce design reçoit des nœuds, leurs ensembles d'accès et leur plan de travail (§3.7) |
| L'ordre des phases d'un pas, le pas fixe, la profondeur du pipelining, le rythme | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; ce design exécute les étapes qu'on lui soumet et dit quand elles finissent |
| Entrées-sorties asynchrones (fichiers, Metal IO) | P4, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` ; en P1, une tâche bloquante est déclarée et ne tourne que sur la famille de service (§3.13) |
| Le thread audio temps réel (politique de contrainte de temps, groupe de travail du système) | P6b, `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` ; sa place dans la règle des workers est prévue dès maintenant (§3.19) |
| La boucle d'événements du thread principal, le thread de soumission au GPU | P2, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` et `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` : ils s'attachent à l'ordonnanceur et déclarent s'ils occupent un cœur (§3.11, §3.19) |
| Le mode jeu de macOS (clé du paquet de l'application) | P7, `application-native.md` (§8, état de l'art) |
| Le panneau de l'éditeur qui montre les workers | P3c au plus tôt ; il n'appellera que les commandes du §9 |

**En quoi ce système fait mieux que l'app de référence.** L'ordonnanceur ne touche pas à l'image :
C-11 est sans objet. Il touche directement au temps de frame CPU (C-10, banc `cmp-1` à
partir de P3). L'app de référence fixe le nombre de workers d'un jeu par une formule figée, plafonnée à
quatre sous macOS, sans distinguer les cœurs (TSK-F7, TSK-F6), et lit ses réglages de
threads au démarrage seulement (TSK-F18). Ici, le nombre de workers est une règle sur ce
que le processus a le droit d'utiliser, rejouée en marche. **Exemple de ce que la règle
donne** (§3.3, table complète) : sur la machine de mesure (8 cœurs performance, 4
efficacité), 8 workers de frame et 4 de service ; sur un PC de 16 cœurs d'un seul niveau,
15 et 1, et les 15 prennent aussi le travail de fond entre deux étapes ; dans un conteneur
limité à 2,5 processeurs, 2 et 1.

| Ce que le système fait mieux | Par rapport à quel constat de spec | Mesure qui le montrera |
|------------------------------|-------------------------------------|------------------------|
| **Aucune allocation par tâche** : une tâche du graphe est une référence de 64 bits, les files ont une capacité fixe qui ne dépend pas du nombre de workers, les tâches à charge fixe viennent d'une réserve allouée au démarrage | `TSK-F1`, `TSK-F2`, `TSK-F19` | C-2 (test bloquant, sonde par tâche) ; `bench/ordonnanceur`, « allocations » |
| **Le nombre de workers suit ce que le processus a le droit d'utiliser**, sans plafond, sur toute forme de machine (un cœur, deux niveaux, trois niveaux, cent vingt-huit cœurs, conteneur limité), et suit ses changements en marche ; chaque classe est **relue** auprès du système | `TSK-F6`, `TSK-F7`, `TSK-F18` ; `CL-15` (demande de priorité sans effet, en silence) | test de la règle sur les topologies de §3.3 et des topologies tirées au hasard (§12) ; C-4 (≥ 80 % d'efficacité à 8 workers sur la machine de mesure) ; suite de tests jouée à 1, 2, 3, 64 et 256 participants forcés (§12) ; test « classe relue » |
| **Un seul monde de files, la priorité avant la localité** : toutes les files rangent les mêmes bandes de priorité ; un participant prend toujours la bande la plus haute qui a du travail | `TSK-F3`, `TSK-F8` | test « urgence d'abord » ; `bench/ordonnanceur`, « inversion » : retard d'une tâche urgente borné par le budget de lot, et chaque dépassement nommé (§3.20) |
| **Chercher du travail ne coûte rien quand il n'y en a pas, et un worker qui n'a rien à faire dort** ; attente active bornée en temps, étalonnée au démarrage sur le coût d'un réveil de la machine où l'on tourne ; aucun réveil périodique de l'ordonnanceur lui-même : au repos, seuls les minuteurs que les modules déclarent réveillent un thread (0,1 réveil par seconde dans la composition par défaut, §3.9) | `TSK-F8`, `TSK-F11`, `TSK-F16` | `bench/ordonnanceur`, « recherche vide » et « repos » (avec les modules par défaut : autant de réveils que les minuteurs déclarés en demandent, §3.9) ; C-5 (`bench/scene-immobile-cpu`, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) : ≤ 1 réveil par seconde pour tout le processus au repos ; un lot de pas où rien ne change coûte un réveil de worker, quel que soit le nombre de pas (test « enchaînement », §12) ; une piste immobile s'endort et ne lance plus de lot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10) |
| **8 Kio de files par participant** au lieu d'environ 1,25 Mio, quel que soit le nombre de workers | `TSK-F17` | `task.worker.list` |

## 2. Exigences reprises des specs

[02-ix-2-exigences-reprises-des-specs.md](002-ordonnanceur-exigences-reprises-des-specs.md)

## 3. Architecture
[03-01-p1-3-architecture.md](003-ordonnanceur-architecture.md)
### 3.1 Deux crates
[03-01-p1-3-architecture.md](003-ordonnanceur-architecture.md)
### 3.2 Module au choix ou socle (DEC-101)
[03-01-p1-3-architecture.md](003-ordonnanceur-architecture.md)
### 3.3 La topologie, et la règle des nombres de workers
[03-01-p1-3-architecture.md](003-ordonnanceur-architecture.md)
### 3.4 Les classes de threads, posées et relues
[03-01-p1-3-architecture.md](003-ordonnanceur-architecture.md)
### 3.5 Trois formes de tâches
[03-01-p1-3-architecture.md](003-ordonnanceur-architecture.md)
### 3.6 Bandes de priorité, files, ordre de prise, vol
[03-01-p1-3-architecture.md](003-ordonnanceur-architecture.md)
### 3.7 Le graphe d'une étape
[03-01-p1-3-architecture.md](003-ordonnanceur-architecture.md)
### 3.8 Le monde pendant une étape : une seule forme pour les trois designs
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.9 Sommeil, réveil, rotation : un worker qui n'a rien à faire ne coûte rien
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.10 Attendre
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.11 Threads attachés, threads dédiés
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.12 Tâches de service et minuteurs
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.13 Travaux de fond : toute la machine quand aucune étape ne tourne
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.14 Voies : séquenceur et limiteur, un seul mécanisme
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.15 Suivre le matériel en marche (DEC-105, point 3)
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.16 Le contrat de l'arène de tâche (`core.md` §6.1), honoré
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.17 Compteurs, durées, profilage, sonde
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.18 Mêmes résultats à 1, 2 ou 8 workers : le contrat de `WorkerLocal` et des sorties rangées
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.19 Les threads qui occupent un cœur sans exécuter de tâches
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.20 Le budget d'un lot : rendre la borne observable
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.21 Une topologie donnée, pour les tests et les autres machines
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.22 Le multijoueur par défaut : rafales, troisième graphe, pistes des canaux (DEC-136)
[03-02-p1-3-8-le-monde-pendant-une-etape-une-s.md](005-ordonnanceur-le-monde-pendant-une-etape-une-s.md)
### 3.23 Seconde passe : domaines, cœurs inégaux, énergie, conseils au système, fils de périphérique et du son, versions GPU
[03-03-3-23-seconde-passe-domaines-curs-inega.md](007-ordonnanceur-seconde-passe-domaines-curs-inega.md)
### 3.24 Troisième passe : panique attrapée par système, cœur du son, écriture de fond, effets (DEC-185, DEC-202, DEC-204)
[03-03-3-23-seconde-passe-domaines-curs-inega.md](007-ordonnanceur-seconde-passe-domaines-curs-inega.md)
### 3.25 Ce que les mesures de `prep-ordonnanceur` imposent (commit mesuré `51bdf39`, résultats versés en `6312072`)
[03-04-3-25-ce-que-les-mesures-de-prep-ordonn.md](008-ordonnanceur-ce-que-les-mesures-de-prep-ordonn.md)
## 4. API publique
[04-01-4-api-publique.md](009-ordonnanceur-api-publique.md)
## 5. Modèle d'exécution

**Les threads du moteur**, par la règle de §3.3 (P1, exemple sans fenêtre). Entre
parenthèses : ce que la règle donne sur la machine de mesure, puis sur un PC de 16 cœurs
d'un seul niveau, à titre d'exemple.

| Thread | Combien | Classe | Ce qu'il fait | Au repos |
|--------|:---:|--------|---------------|----------|
| conducteur de frame (attaché, rôle `Conductor`, `CoreOccupancy::Sleeping` ; en P1 le thread principal de l'exemple, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5) | 1 | `Critical` | décide ; soumet les lots de pas et de service (une tâche de départ chacun), donne la période d'image visée, reçoit l'entrée par son port ; n'évalue aucun plan, n'exécute aucune tâche | dort dans son propre réveil (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) |
| workers de frame | `f` de la règle (8 ; 15) | `Critical` | bandes `Urgent` et `Frame` ; pas de fond entre deux étapes (§3.13) | `park` sans échéance |
| workers de service | `s` de la règle (4 ; 1) | `Economy` sur une machine à plusieurs niveaux, `Standard` sur un seul (§3.4) | bandes `Service` et `Deferred`, minuteurs ; aident la frame quand leurs cœurs sont rapides (§3.6) | `park` ; avec échéance pour le gardien du temps seulement si un minuteur est armé |
| point d'entrée `link` (dédiés, `Sleeping`) | selon la forme retenue par `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | `Economy` | sockets | attente du système |
| client du profileur | ses threads | — | build instrumenté seulement (DEC-093) | — |

En P2, le thread principal (boucle d'événements) s'attache en rôle `Main` ; le thread de
soumission au GPU se déclare `DuringFrame` et la règle retire un worker de frame (§3.19) ;
si le conducteur passe sur un thread à lui, ce thread est créé par `spawn_dedicated` puis
s'attache en rôle `Conductor` (P2 décide ; `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5 recommande le thread dédié,
déclaré `Sleeping`).

**Place dans le pipelining (D3).** La simulation N+1 et la préparation du rendu N sont
deux graphes qui peuvent tourner **en même temps** sur les mêmes workers, chacun dans sa
bande et avec sa propre entrée ; un lot de n pas réarme son graphe sans repasser par le
conducteur (§3.7) ; `run_graph_after` enchaîne deux étapes sans attente. Le GPU N−1 n'est
pas du travail CPU. Les barrières d'un pas sont les nœuds exclusifs que `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` déclare ;
l'ordonnanceur n'en ajoute aucune.

**Ce que coûte chaque opération.** Les budgets valent **sur la machine de mesure** ; ils
sont confirmés par le banc annoncé `bench/ordonnanceur` après l'implémentation. Sur une
autre machine, le seuil n'est pas un nombre de nanosecondes : c'est la **barre relative** de
`prep-ordonnanceur` D, mesurée sur la même machine (notre ordonnanceur au moins aussi rapide
que la meilleure bibliothèque de tâches, au p50 et au p99, avec zéro allocation), et le zéro
réveil au repos, qui ne dépend d'aucune machine (DEC-105, point 4).

| Opération | Ce qu'elle fait | Budget proposé (machine de mesure) |
|-----------|-----------------|----------------|
| lot pris dans l'emplacement de suite | aucune file ; une lecture atomique (numéro d'étape) ; à la fin, une décrémentation | ≤ 10 ns hors travail |
| poser puis reprendre dans sa file locale | poser : deux lectures, une écriture d'emplacement, une barrière de publication, une écriture ; reprendre : une écriture, une barrière, une lecture (une comparaison-échange seulement pour le dernier élément) | ≤ 15 ns la paire |
| couper une plage | un calcul et une pose de la moitié haute | ≤ 15 ns |
| fin d'un nœud | deux écritures (compteurs remis) ; une décrémentation pour le graphe ; une par suivant | ≤ 10 ns + 3 ns par suivant |
| nœud sans travail (plan = 0) | l'appel du plan par le worker qui le rend prêt, la fin du nœud sur place ; ni file, ni réveil | ≤ 20 ns ; au-delà de `task.inline_plans_max` nœuds prêts d'un coup, les plans se partagent entre participants (§3.7) |
| pas où rien ne change (graphe de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, au moins six nœuds exclusifs) | départ, nœuds exclusifs enchaînés sur un même worker par son emplacement de suite, nœuds vides finis sur place, réarmement sur le même worker | un réveil par lot, aucun par pas ; ≤ 25 µs de CPU par pas, tous threads (seuil de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) `[à mesurer : bench/ordonnanceur, « pas vide »]` ; à 120 pas par seconde (DEC-116), une piste éveillée qui ne change rien coûte donc jusqu'à 120 réveils et 3 ms de processeur par seconde, le double de 60 : c'est ce que son sommeil (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.10) évite |
| fin anticipée (`EndRun`) | le nœud remet son compteur ; dépôt dans le port | un dépôt, un `unpark` |
| nœud exclusif | prise et rendu de l'emprunt de l'entrée (deux opérations atomiques) ; la barrière : les participants sans travail s'endorment, puis sont réveillés par les nœuds suivants | surcoût d'une barrière ≤ 5 µs au p50, ≤ 30 µs au p99 `[à mesurer : bench/ordonnanceur, « barrière »]` |
| réarmer le pas suivant | remettre un compteur, avancer la base de versions, traiter la racine sur le même worker | ≤ 1 µs, sans allocation, sans file |
| vol réussi | lectures du masque, barrière, lecture d'emplacement, une comparaison-échange | ≤ 100 ns |
| recherche dans une bande sans travail | une lecture par mot de masque (un mot jusqu'à 64 participants, un de plus par tranche de 64) + une lecture de longueur | ≤ 10 ns par bande jusqu'à 64 participants, plus une lecture par tranche de 64 au-delà |
| réveil d'un worker (côté réveilleur) | barrière, lecture du compteur de chercheurs, lecture et comparaison-échange du masque, `unpark` (un appel au système si le thread dort) | ≤ 5 µs au p99 ; **manqué** : de 6,96 à 83,8 µs au p99 (partie B, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, §3.25 point 4). Raccord avec `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.5 (≤ 1 µs, moyenne des 99 % les plus bas, pour le réveil du conducteur) : même appel, `unpark`, deux budgets qui ne lisent pas la même chose — ici la **queue** (p99) du réveil d'un worker, qui retarde le départ d'un lot ; là le **coût ordinaire** (moyenne sans le pour cent le plus lent) du réveil du conducteur par une commande, payé à chaque commande. Les deux se tiennent ensemble ; les deux sont manqués sur la machine de mesure |
| réveil jusqu'à ce que le worker tourne | sémaphore du système | ≤ 50 µs au p99 ; **manqué** : 660 µs au p99 après 50 µs de sommeil (partie B, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) |
| attente d'un thread `Participant` | coopérative ; au plus une rotation et un `park` par exécution | aucune si du travail reste |
| fin d'un lot pour le conducteur | l'entrée revient aussitôt par son port (un dépôt dans une file sans verrou), puis son réveil | un `unpark` par lot |
| emprunt d'un bloc (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`, forme B) | deux opérations atomiques sur la ligne du bloc ; l'emprunt du magasin, une fois par nœud (défaut de `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9) | aucun coût lisible au-delà du bruit (DEC-130 ; le seuil de 1 % est retiré) ; `prep-ecs` Q-ECS10 l'a lu dans le bruit ; `[à mesurer : bench/ordonnanceur, « emprunts »]` |
| participant au repos | rotation bornée, puis `park` | 0 CPU ; réveils = ceux des minuteurs armés (0,1 par seconde dans la composition par défaut, §3.9) |

## 6. Mémoire

| Donnée | Taille | Allocation | Durée |
|--------|--------|------------|-------|
| files locales | 256 × 8 octets par bande, 4 bandes : **8 Kio par participant**, plus deux lignes de 128 octets (sommet, base) par file | démarrage, pour `task.max_participants` | processus |
| files globales | 4 bandes × `task.global_queue_slots` (`auto` : 16 par participant possible, au moins 1 024) × 16 octets : 64 Kio sur une machine de 12 cœurs, 256 Kio à 256 participants | démarrage | processus |
| boîtes de réception | 256 × 16 octets par bande servie et par thread attaché | à l'attache | jusqu'au détachement |
| masques (bandes, dormeurs, chercheurs) | un mot par tranche de 64 participants, chacun sur sa ligne | démarrage | processus |
| compteurs par participant | 2 lignes de 128 octets | démarrage | processus |
| réserve de tâches à charge fixe | `task.fixed_task_slots` (`auto` : 64 par participant possible, au moins 4 096) × 64 octets : 256 Kio sur une machine de 12 cœurs, 1 Mio à 256 participants | démarrage | processus |
| table des graphes | `task.graphs.initial` emplacements, puis des segments de taille double, ajoutés à la compilation | compilation, hors frame | processus |
| `BlockOutput<T>` | une cellule par bloc du plan, capacité gardée | construction du nœud ; croissance à la barrière qui le précède, hors régime établi | vie du nœud |
| graphe compilé | par nœud ~48 octets + 4 octets par arête + compteurs alignés par groupe | compilation, hors frame | jusqu'au remplacement |
| arène par participant | `memory.arena.initial_bytes` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (1 Mio proposé) | démarrage | processus |
| pile d'un thread | réglage par rôle (§9) | création du thread, hors frame | vie du thread |

**Budget par frame en régime établi : 0 allocation** dans tout l'ordonnanceur (graphe,
files, réveils, voies, minuteurs, tâches à charge fixe). Les seules allocations sont à la
compilation d'un graphe, à la création d'un thread, à l'ouverture d'une voie, et dans une
tâche en boîte (hors de la frame). **Quand rien ne change** : un graphe dont aucun nœud n'a
de travail ne pose aucune tâche et ne réveille personne ; sans minuteur armé, aucun thread
ne se réveille.

Faux partage : chaque sommet, base, masque, compteur et état de participant est un
`CacheAligned` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (128 octets sur la machine de mesure) ; les emplacements des
files sont lus par les voleurs, écrits par le propriétaire : leur partage est celui de
l'algorithme, borné à la ligne de l'emplacement volé.

## 7. Défauts évités

| # | S'applique ? | Réponse du design | Vérification |
|---|:---:|---|---|
| D1 | oui | Aucune donnée de jeu dans l'ordonnanceur ; une tâche est un indice, jamais un pointeur compté ; les tâches atteignent l'ECS par emprunts vérifiés. Possessions partagées (`Arc`) : une par monde (le stockage, tenu par la valeur `World` et, par une `StorageShare` opaque, par les nœuds de systèmes), une par graphe compilé et une pour l'état de l'ordonnanceur ; ce sont de l'infrastructure, pas des données de jeu (lecture écrite en §3.8, la même que `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9) ; leurs comptes ne bougent qu'à la création d'un monde, à la compilation, à l'installation et au retrait d'un graphe, jamais en régime établi. | revue : aucun `Rc`/`Arc` dans une `TaskPayload` ni dans `TaskContext` ; test `graph_count_steady` |
| D2 | oui | Tout le design : workers à vol de travail, graphe par frame dont le parallélisme vient des accès déclarés, priorité commune, aucun thread nommé avec ses files. | C-4 (`bench/ecs-scaling`) ; `bench/ordonnanceur` ; test « urgence d'abord » |
| D3 | oui | Deux graphes (simulation N+1, préparation N) tournent ensemble ; `run_graph_after` enchaîne sans attente ; aucune synchronisation ajoutée. | test : deux exécutions concurrentes, aucune n'attend l'autre hors de ses arêtes ; revue de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` |
| D4 | oui | Tâches sans allocation, files fixes à toute échelle (plages coupées à la demande), réserve fixe ; entrée déplacée sans allocation ; pas réarmés sans allocation ; arènes de tâche. | **C-2, test bloquant** ; sonde par tâche (§3.17) |
| D5 | non | Sans objet : aucune réflexion ; les noms des nœuds sont des chaînes statiques. | — |
| D6 | non | Sans objet : aucun pipeline GPU. | — |
| D7 | non | Sans objet : aucun rendu. | — |
| D8 | non | Sans objet : aucune synchronisation GPU. | — |
| D9 | non | Sans objet : aucune logique interprétée ; une `TaskKind` est une fonction compilée. | — |
| D10 | non | Sans objet pour l'itération ; le poids des deux dépendances nouvelles sur le build se mesure (D14). | — |
| D11 | non | Sans objet : pas d'éditeur en P1. | — |
| D12 | oui (DEC-136) | Ni position ni transport ici ; les systèmes de réplication seront des nœuds ordinaires ; une rafale de resimulation est une exécution ordinaire, une piste qui prédit a un troisième graphe, les canaux d'un serveur sont des pistes, et les travaux du réseau ont leurs formes (§3.22) : rien n'est greffé après coup | `burst_rearms_and_never_overlaps` ; `bench/ordonnanceur`, partie « canaux » |
| D13 | oui | Aucune I/O sur un worker de frame : une tâche déclarée bloquante est refusée dans les bandes `Urgent` et `Frame` (`task.blocking_in_frame_band`) et ne tourne que sur la famille de service, plafonnée. | test : poser une tâche bloquante en bande `Frame` rend l'erreur ; revue |
| D14 | oui | Deux petites crates, la topologie en couche 0 sans dépendance du moteur hors `t3dd_base` ; aucune API générique entre crates hors `WorkerLocal<T>` ; frontière par objet-trait (`FrameTask`). Le poids de `gdt-cpus` et `objc2-foundation` se mesure. | `prep-ordonnanceur` F ; mesure « socle » de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` |
| D15 | oui | Aucune attente bloquante dans une frame ; inversion de priorité bornée par le budget de lot, chaque dépassement nommé (§3.20) ; pas de fond bornés de même (§3.13) ; réveil d'avance ; rotation étalonnée sur le coût d'un réveil de la machine ; aucune création de thread ni compilation de graphe dans une frame. | `bench/ordonnanceur` : retard d'une tâche urgente, temps de démarrage d'une étape après repos ; C-6 en P2 |
| D16 | oui | Un worker sans travail dort sans échéance ; un nœud sans travail ne pose rien ; aucun minuteur sans tâche ; un module éteint n'a aucun nœud. | test « repos » (composition par défaut : réveils = somme des cadences des minuteurs armés) ; C-5 ; test « module éteint » |

Défauts locaux relevés par la spec :

| Défaut de spec | Réponse du design | Vérification |
|----------------|-------------------|--------------|
| `TSK-F1` une allocation par tâche | trois formes de tâches, dont deux sans allocation (§3.5) | C-2, sonde par tâche |
| `TSK-F2` dépendances par pointeurs, listes sous verrou, références comptées | tableaux plats compilés, compteurs atomiques, aucun verrou (§3.7) | revue ; `bench/ordonnanceur` |
| `TSK-F3` threads nommés hors ordonnanceur | threads attachés dans le même ordre de prise (§3.11) | test « urgence d'abord » avec un nœud lié à un thread attaché |
| `TSK-F4` attente sans pompage depuis un thread nommé | l'attente d'un thread attaché vide sa boîte de réception (§3.10) | test : une tâche liée au thread qui attend s'exécute pendant l'attente |
| `TSK-F5` compensation par threads supplémentaires | aucune ; attente coopérative ; attente dans une tâche interdite (§3.10) | test : nombre de threads constant sous charge ; `task.status` |
| `TSK-F6` aucune topologie hétérogène | niveaux lus, deux familles, classes posées et relues (§3.3, §3.4) | `task.topology.get`, test « classe relue » |
| `TSK-F7` plafond de 4 workers sous macOS | aucun plafond ; une règle sur les unités permises, sur toute forme de machine (exemple : 8 et 4 sur la machine de mesure), rejouée en marche (§3.3, §3.15) | test de la règle sur topologies injectées ; `task.topology.get` ; C-4 |
| `TSK-F8` vol linéaire et biaisé, localité avant priorité | masques par bande, départ au hasard, priorité d'abord (§3.6) | `bench/ordonnanceur`, « recherche vide » et « inversion » |
| `TSK-F9` pool à section critique unique | aucune section critique ; files sans verrou | revue |
| `TSK-F10` priorité de thread changée par tâche | jamais ; un travail de fond cède sa place par `should_yield` (§3.13) | revue : aucun appel de classe hors démarrage et repos |
| `TSK-F11` rotation fixe en cycles | rotation bornée en temps, étalonnée au démarrage sur la machine, 0 pour le service sur cœurs lents (§3.9) | `prep-ordonnanceur` B ; test d'étalonnage |
| `TSK-F12` contexte capturé et traçage dès la création | rien capturé ; zones seulement dans le build instrumenté ; durée par nœud coupable (§3.17) | test : sans feature ni réglage, aucune lecture d'horloge par tâche |
| `TSK-F13` aucun héritage de priorité | inversion évitée par construction (Q-6) | `bench/ordonnanceur`, « inversion » |
| `TSK-F14` deux interfaces de lancement aux sémantiques voisines | une interface : trois formes de tâches aux règles écrites (§3.5) | revue |
| `TSK-F15` événement sur condition et mutex | `park`/`unpark` sur sémaphore, sans verrou (§3.9) | `prep-ordonnanceur` B |
| `TSK-F16` sondage déclaré ≠ effectif | aucun sondage ; tout réglage appliqué au démarrage et à chaque changement (§9) | test de couverture de `reglages.md` : valeur déclarée = valeur effective |
| `TSK-F17` files de 1,25 Mo par worker | 8 Kio (§6) | `task.worker.list` |
| `TSK-F18` redémarrage complet pour changer la configuration | workers ajoutés et retirés en marche, y compris quand le matériel disponible change ; classe reposée au repos (§3.4, §3.15) | test : changer `task.frame_workers` pendant 100 frames, aucune frame perdue |
| `TSK-F19` pool de liens jamais rendu, plafonné, fatal | aucune structure à nœuds ; épuisement défini (§3.6) | tests d'épuisement de chaque file |
| `TSK-F20` séquenceur à planification complète par maillon | voie : une tâche de vidage exécute les éléments à la suite (§3.14) | `bench/ordonnanceur`, « voie » |

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-CPU-1` SoA, alignement, pas de faux partage | MUST | oui (pour l'ordonnanceur) | tout état écrit par un thread et lu par d'autres sur sa ligne de 128 octets (§6) ; le SoA des données : `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | mesurable |
| `T-CPU-2` SIMD sur les boucles chaudes | MUST | non ici | aucune boucle de calcul dans l'ordonnanceur ; les lots qu'il découpe sont faits pour les boucles SIMD de `t3dd_math` | sans objet |
| `T-CPU-3` mimalloc, arènas, pools | MUST | oui (usage) | arène par participant prêtée à chaque tâche (§3.16) ; réserve fixe de tâches | mesurable |
| `T-CPU-4` ordonnanceur conscient de la topologie | MUST | **oui** | niveaux lus, deux familles, classes par rôle posées et relues ; affinité stricte impossible sous macOS : remplacée par la classe (§3.3, §3.4) | mesurable pour la topologie et la relecture ; **adaptée** pour le placement ; mesuré (partie A, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`, sous charge étrangère, §3.25) |
| `T-CPU-5` files sans verrou, aucun mutex sur le chemin d'une frame | MUST | **oui** | files fixes en Rust sûr, file globale bornée, réveil sans verrou (§3.6, §3.9) | mesurable |
| `T-CPU-6` pas fixe et interpolation | MUST | non ici | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` ; l'ordonnanceur exécute les étapes qu'on lui soumet | — |
| `T-CPU-7` grandes pages | SHOULD | non | sans objet ici (`core.md` §6.3) | spécifiée seulement |
| `T-CPU-8` changements d'état différés | SHOULD | non ici | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` ; l'ordonnanceur garantit qu'aucun nœud ne tourne pendant leur application (frontière de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | mesurable |
| `T-LAT-6` aucune allocation système, I/O ni compilation dans une frame | MUST | oui | §6 ; tâches bloquantes hors des bandes de frame (D13) ; compilation de graphe hors frame | mesurable |
| `T-PIL-1` registre de commandes unique | MUST | oui (ses commandes) | §9 | mesurable |
| `T-PIL-2` mode sans fenêtre | MUST | oui | aucun besoin de fenêtre ; l'exemple `p1-simulation` est sans fenêtre | mesurable |
| `T-PIL-3` test de parité | MUST | oui (ses commandes) | ses commandes entrent dans le test de `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | mesurable |
| `T-REG-1` registre de réglages unique | MUST | oui (ses réglages) | §9 ; mécanisme : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | mesurable |
| `T-REG-3` test de couverture des réglages | MUST | oui (ses réglages) | ses réglages entrent dans le test de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` | mesurable |
| `T-NET-1` réseau : rafales de resimulation, plusieurs canaux par processus | SHOULD (P9) | préparé (DEC-136) | §3.22 : rafales comme exécutions ordinaires d'un troisième graphe, une piste par canal | mesurable (partie « canaux » de `bench/ordonnanceur`) |
| `T-CPU-18` cale de conseil de performance (seconde passe) | SHOULD | oui, vide | `PerfHintSink`, appelée avec la période visée et la durée réelle des lots ; Android en P2/P7 (§3.23, point 3) | conçu : B10 sur Android |
| `T-CPU-19` domaines de cache et de mémoire, vol « domaine d'abord » | SHOULD | oui (règle) | domaines et nœuds dans `CpuTopology`, affectation pure, `task.steal.domain_first` (§3.23, point 1) | règle testée sur topologies injectées ; B5 conçu |
| `T-CPU-20` CPU Sets sous Windows, chaîne de capacité sous Linux | SHOULD | en partie | classe d'efficacité lue ; drapeaux d'allocation absents en P1, dits ; chaîne de repli écrite (§3.23, point 2) | test de lecture sur textes d'exemple |
| `T-CPU-22` bancs d'allure élargis (part de l'ordonnanceur) | SHOULD | oui | `bench/ordonnanceur` aux profils 2, 4 et beaucoup de cœurs ; la cadence de 120 reste partout jusqu'au banc d'énergie par image (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | à mesurer |
| `T-CPU-23` fin de nœud pour cœurs inégaux | NICE | oui, à confirmer | `task.tail_fast_only`, retirée si B4 ne la justifie pas (§3.23, point 4) | à mesurer : B4 |
| `T-CPU-17` attente précise propre à chaque plateforme | MUST | oui (pour sa part) | la marge de minuterie du thread du conducteur se pose par `AttachedThread::set_timer_slack` (§3.23, point 5) ; les threads d'aide de `HelperSleepWaiter` se créent par `spawn_dedicated` ; l'attente elle-même : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, point 7 | Linux et Windows conçus |
| `T-PHY-5` parallélisme de la physique par les seules tâches de l'ordonnanceur, groupé par domaine | MUST | oui (le moyen) | lots et vol « domaine d'abord » (§3.23, point 1) ; aucun nombre de cœurs supposé (§3.15) ; la physique s'en sert en P5 | `prep-physique-scaling` (P5) |
| `T-ANI-15` tâche « lot de personnages » avec version GPU déclarée | MUST | oui (la déclaration) | `gpu_variant` et `Determinism` d'un nœud (DEC-173, §3.23, point 10) ; le budget de l'animation : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, point 9 | test de forme ; `prep-anim-budget` (P6b) |
| `T-FILM-1` source d'horloge extérieure | MUST | oui (son thread) | `DedicatedRole::Peripheral { clock }` (§3.23, point 6) ; la source et la boucle : `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.16, point 3 | test |
| `T-CPU-24` minuteurs regroupés, fond qui cède à l'énergie | SHOULD | oui | tolérance par minuteur, marge de minuterie sous Linux, pause de `Deferred` (§3.23, point 5) | test ; banc « repos » |
| `T-WEB-3` fils fournis, zéro fil de travail ; `T-WEB-7` rien ne bloque le fil principal du navigateur (troisième passe, chemins 1 et 2, DEC-211, DEC-215) | MUST | oui | `ThreadProvider` (`NativeThreads`, `NoThreads`, Workers en P8b) ; réglages à 0 (§3.24, point 6) | `zero_worker_threads_run_everything_on_caller`, `caller_that_may_not_block_never_waits` |
| `T-NON-63` une attente bloquante sur le fil principal du navigateur (troisième passe) | à ne pas faire | tenu | `caller_may_block` faux : aucune attente bloquante, l'attente coopérative rend « pas encore » (§3.24, point 6) | `caller_that_may_not_block_never_waits` |
| `T-JEU-8` panique attrapée par système, jeu qui continue (troisième passe, DEC-204) | MUST | oui | `catch_unwind` à la frontière de chaque lot de système, nœud suspendu, sujet et commande (§3.24, point 1) ; profil `game-release` : `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18 | `panicking_system_is_suspended_others_run` ; `prep-panne-systeme` |
| `T-AUD-3` classe temps réel déclarée par le son, son cœur gardé (troisième passe) | MUST | oui (la place) | `RealtimeAudio` refusée visiblement en P1 (§3.23, point 7) ; aucun worker de frame sur son cœur (§3.24, point 2) ; le dossier d'`unsafe` : P6b | `audio_core_kept_free_of_frame_workers` |
| `T-JEU-17` écriture de sauvegarde en fond, hors du chemin de l'image (troisième passe) | MUST | oui (la règle) | tâche déclarée bloquante, famille de service seulement (§3.24, point 3) ; la photo et le format : `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | `blocking_write_never_runs_on_a_frame_worker` ; `prep-sauvegarde-fond` |
| `T-EFX-1`, `T-EFX-29` deux versions d'une tâche d'effets, budget à elles (troisième passe) | MUST, SHOULD | oui (la déclaration) | `gpu_variant` avec `Determinism::Free` ; budget de famille de `frame.md` (§3.24, point 5) ; le répartiteur : P2 | `gpu_variant_declared_never_chosen_in_p1` |
| étude de l'éditeur (DEC-207) : interface de l'éditeur sans prendre la frame du jeu ; aucune ligne T-EDI ne vise l'ordonnanceur (troisième passe) | décision (DEC-207) | oui | processus à part, bandes de son propre graphe, `task.editor.class_while_playing` (§3.24, point 4) | `editor_lowers_its_class_while_child_plays` |
| `T-NON-11` ne pas changer Chase–Lev, la plage coupée ; ni fibres, ni files à blocs, ni battement par thread ; aucune fonction absente parce qu'une machine ne la porte pas | à ne pas faire | tenu | les bancs `prep-ordonnanceur` C et D élargis (BWoS, `forte`, `bevy_tasks`) le confirment ou non (§12) | à mesurer |
| DEC-173 : une tâche peut déclarer une version GPU | — | oui, déclarée | `gpu_variant` et `determinism`, refus sur un nœud au déterminisme exigé (§3.23, point 8) | test |

Aucune technique MUST du chantier n'est en écart du fait de ce design ; T-CPU-2, T-CPU-6
et T-CPU-8 sont portées par leurs designs.

### État de l'art

Recherches du 2026-11-17.

| Technique récente | Source et date | Gain attendu ici | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|------------------|:---:|---------------------------------------------------|
| File de vol fixe, emplacement « tâche suivante » non volable, au plus la moitié des workers qui cherchent, réveil seulement si personne ne cherche | Tokio, « Making the Tokio scheduler 10x faster », 2019-10-13, https://tokio.rs/blog/2019-10-scheduler | moins de réveils et de disputes ; localité des chaînes | **oui** (§3.6, §3.9) | `bench/ordonnanceur` |
| File de Chase et Lev prouvée pour les modèles mémoire faibles (ARM), forme C11 à opérations atomiques | Lê, Pop, Cohen, Zappa Nardelli, « Correct and Efficient Work-Stealing for Weak Memory Models », PPoPP 2013, https://fzn.fr/readings/ppopp13.pdf | une file de vol sans verrou **en Rust sûr** (emplacements `AtomicU64`), sans allocation | **oui** (§3.6) | essai compilé (§3.8) ; `prep-ordonnanceur` C donne la barre ; tests sous vérificateur de modèle (§12) |
| Ordonnancement par battement : créer du parallélisme seulement à intervalle, découpage à la demande | Acar, Charguéraud, Guatto, Rainey, Sieczkowski, « Heartbeat Scheduling », PLDI 2018, https://www.chargueraud.org/research/2018/heartbeat/heartbeat.pdf ; mis en œuvre par `chili` 0.2 (2024) et `forte` 1.0 bêta (2025, lus dans leur source) | moins de tâches pour le même équilibrage | **en partie** : la plage d'un nœud se coupe en deux à la demande (§3.7), ce qui borne aussi l'occupation des files à toute échelle ; le battement lui-même (créer du parallélisme à intervalle de temps) s'ajoute plus tard si `bench/ordonnanceur` montre moins de 80 % d'efficacité à 8 workers. `chili` lui-même est écarté (§10) | `bench/ordonnanceur`, partie « équilibrage » |
| Guide d'Apple : classes de qualité de service plutôt que priorités POSIX ; vol de travail avec au moins trois fois plus de tâches que de cœurs ; pas d'attente active, pas de cession du cœur | « Tuning your code's performance for Apple silicon », https://developer.apple.com/documentation/apple-silicon/tuning-your-code-s-performance-for-apple-silicon (lu le 2026-11-17) | placement orienté, cœurs efficacité utilisés, moins d'énergie gâchée | **oui** : classes par rôle (§3.4), `task.batches_per_participant` = 4 (§9), rotation courte et réglable, jamais de cession (§3.9) | `prep-ordonnanceur` A et B |
| Exposé technique d'Apple pour les jeux : un pool à la taille du nombre de cœurs lu par `hw.perflevel*`, vol de travail, réveiller juste ce qu'il faut, éviter attente active et cession, la politique à tourniquet pour des workers de frame si besoin (elle sort le thread des classes pour de bon), lignes de cache de 128 octets | « Tune CPU job scheduling for Apple silicon games », Apple Tech Talks 110147 (2021), https://developer.apple.com/videos/play/tech-talks/110147 | même chose ; la politique à tourniquet est une option | **oui**, sauf le tourniquet : mesuré par `prep-ordonnanceur` A et publié, jamais pris par défaut (question 2, DEC-108) | `prep-ordonnanceur` A |
| Ne pas faire dépendre un travail de haute classe d'un travail de basse classe (l'outil de vérification des threads d'Xcode le signale) | « Scheduling CPU work efficiently », https://developer.apple.com/documentation/xcode/scheduling-cpu-work-efficiently (lu le 2026-11-17) | pas d'inversion de priorité | **oui** : refusé à la compilation du graphe (§3.7) | test `task.graph_band_inversion` |
| Placement observé : arrière-plan seulement sur les cœurs efficacité, classes hautes de préférence sur les cœurs performance, débordement sur les cœurs efficacité quand tout est pris | Eclectic Light, « Tune for Performance: Core types », 2024-12-17, https://eclecticlight.co/2024/12/17/tune-for-performance-core-types/ ; commentaire de `gdt-cpus` 0.2606.1 (« utilitaire et en dessous vers les cœurs efficacité, mesuré ») | hypothèse de départ du choix des classes | **hypothèse**, pas un fait, déjà mise en doute par l'essai à blanc du banc (indicatif, essai à blanc non publié (branche `lot/P1-prep-ordonnanceur`, commit `79544ad`) ; machine chargée, pas une mesure, ne fonde aucune règle) : un thread seul en arrière-plan n'y allait pas sur un cœur lent ; la séparation n'apparaissait que tous cœurs occupés ; confirmé par la partie A (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) : un thread seul tourne aussi vite qu'un interactif tant que la machine n'est pas occupée | `prep-ordonnanceur` A |
| Mode jeu de macOS (clé de l'application) | WWDC25, session 209, https://developer.apple.com/videos/play/wwdc2025/209/ | plus de ressources au jeu | **plus tard (P7)** : c'est une clé du paquet de l'application ; son effet sur les cœurs n'est établi que par des observations tierces | rapport de P7 |
| Linux : bornes d'utilisation par tâche (`uclamp`) pour orienter vers les gros ou les petits cœurs | https://docs.kernel.org/scheduler/sched-util-clamp.html (lu le 2026-11-17) | **non appliquée** : aucune interface sûre (§10, « Frontières non Rust ») ; sous Linux, l'affinité au niveau rapide (`task.pin_workers = level`, §3.4) oriente le placement à sa place | non appliquée ; à rouvrir avec une machine Linux à deux niveaux | — |
| Windows : niveaux de qualité de service, « Eco » par `SetThreadInformation` (`ThreadPowerThrottling`) | https://learn.microsoft.com/en-us/windows/win32/procthread/quality-of-service (mise à jour 2025) | **non appliquée** : `gdt-cpus` ne l'offre pas ; candidate écrite en §10 (`win32-ecoqos`), à peser quand une machine Windows le permettra ; sous Windows, `Economy` et `Idle` sont des priorités de thread | non appliquée | — |
| Fibres (piles commutées à la main) pour attendre dans une tâche | pratique connue des moteurs | attendre sans bloquer | **non** : commuter une pile demande `unsafe` ou de l'assembleur, et casse l'arène et le journal liés au thread ; l'interdiction d'attendre dans une tâche rend les fibres inutiles (§11) | — |
| Une correction de prédiction rejouée en rafale, dans la boucle du jeu, au moment où la session la demande (GGRS : la session rend une liste de demandes — charger un état, puis avancer d'un pas plusieurs fois — que le jeu exécute aussitôt) ; DEC-136 | https://docs.rs/ggrs/0.13.0/ggrs/enum.GgrsRequest.html (lu le 2026-11-18) ; étude `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md`, « Coût d'une mauvaise prédiction » | une correction qui tient dans une image | **oui, et au-delà** : une rafale est une exécution ordinaire d'un troisième graphe, dans la bande `Urgent`, sous un budget en fraction du pas, étalée sur plusieurs lots si elle le dépasse ; elle n'arrête jamais l'image ni les autres pistes (§3.22) | test `burst_rearms_and_never_overlaps` ; `bench/resimulation` (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) |
| Seconde passe : vol par domaine de cache et de mémoire (l'ordonnanceur `scx_lavd` de Linux range par cache partagé, type de cœur et nœud mémoire) | étude `etude-p1-ordonnanceur-frame.md` §2.4 (docs.rs `scx_lavd` 1.1.0) | moins de trafic entre complexes et entre sockets | **oui**, la règle (§3.23) | B5, conçu |
| Session de conseil de performance d'Android (durée visée, durée réelle) | https://developer.android.com/ndk/reference/group/a-performance-hint (lu par l'étude et le 2026-11-18) | la fréquence monte à temps sur téléphone, sans affinité | **oui**, la cale (§3.23) ; le chemin en P2/P7 | B10, conçu |
| Marge de minuterie par thread sous Linux (`PR_SET_TIMERSLACK`, 50 µs pour le premier processus, héritée) | https://man7.org/linux/man-pages/man2/pr_set_timerslack.2const.html ; rustix 1.1.6, `set_current_timer_slack` | réveils regroupés pour le service | **oui**, service seulement (§3.23) | banc « repos » |
| Fil temps réel du son : groupe de travail de l'appareil (Apple), MMCSS « Pro Audio » (Windows), rtkit (Linux), rappel de l'audio du NDK (Android) | étude `etude-audio.md` §2.1 (Microsoft Learn « Low Latency Audio », 2025-03-26 ; guide de l'audio à faible latence du NDK) | aucun bloc de son en retard | **oui**, la classe et son refus visible (§3.23) ; la pose en P6b | P6b |

### Notions tirées de Trillion3D

Sans objet : `docs/regles/11-trillion3d.md` n'attache aucune étude à ce design, et
l'ordonnanceur natif n'a pas d'équivalent dans le moteur web à l'export (ci-dessous).

### Export web

| Fonction du système | Chemin 1 : par Trillion3D (DEC-215, principal) | Chemin 2 : notre moteur avec WebGPU (DEC-215, P8b) | Ce que fait l'export |
|---------------------|:---:|:---:|----------------------|
| Graphe de frame | réduite | gardée | chemin 1 : les systèmes de la logique de jeu compilée en WebAssembly (DEC-041) s'exécutent dans l'ordre du graphe compilé, sans fil à eux (`NoThreads`, T-WEB-3) ; chemin 2 : le même ordonnanceur, sur le fournisseur de fils de la page (§3.24 point 6) |
| Fils de travail | aucun | zéro, ou une réserve de Workers | `ThreadProvider` : `NoThreads` au chemin 1 et dans la variante à un seul fil ; la réserve de Workers quand la page est isolée (DEC-211) ; le fil principal n'attend jamais (T-WEB-7) |
| Topologie, classes de threads | perdue | réduite | chemin 1 : rien de `t3dd_topology` ; chemin 2 : le nombre de fils que donne la page (`navigator.hardwareConcurrency`, P8b), sans classes ni placement |
| Travaux de fond, minuteurs | réduite | gardée, réduite | chemin 1 : portés par ce que l'export choisit côté page ; chemin 2 : la bande `Deferred` sur les Workers, ou entre deux images à zéro fil ; signalé dans le rapport d'export |
| Rafales, plusieurs pistes pour des canaux (DEC-136) | perdue | réduite | chemin 1 : la page n'a qu'une piste et pas de resimulation ; chemin 2 : décidé par `export-web-webgpu.md` |

## 9. Surface de commande
[09-01-9-surface-de-commande.md](010-ordonnanceur-surface-de-commande.md)
### Réglages
[09-01-9-surface-de-commande.md](010-ordonnanceur-surface-de-commande.md)
### Dans l'éditeur
[09-01-9-surface-de-commande.md](010-ordonnanceur-surface-de-commande.md)
## 10. Stack et dépendances

### Le choix qui commande le reste : notre boucle de workers, ou une bibliothèque de tâches

Lu dans les sources le 2026-11-17 : `rayon-core` 1.13.0 (`sleep/`, `latch.rs`,
`registry.rs`, `scope/`, `job.rs`), `chili` 0.2.1, `forte` 1.0.0-beta.2, `bevy_tasks`
0.20.1, `crossbeam-deque` 0.8.8, `crossbeam-queue` 0.3.14, `crossbeam-utils` 0.8.23 ; et
l'essai compilé de §3.8. Critères de DEC-102, dans l'ordre : **capable**, **rapide**,
**réversible**.

| Besoin du moteur (et le chantier où il arrive) | notre boucle (bibliothèque standard + files à nous + `crossbeam-queue`) | `rayon-core` 1.13 | `chili` 0.2 | `forte` 1.0 bêta | `bevy_tasks` 0.20 | Si cela manque : ce que coûte de le compléter |
|-----------------------------------------------|------|------|------|------|------|------|
| la boucle possède l'arène et la prête à chaque tâche, contrat (a) de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` (P1) | offert (essai) | absent : arène locale au thread en remplacement (forme C de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | absent | absent | absent | — |
| aucun verrou sur le chemin d'une frame, réveil compris (P1) | offert : `park`/`unpark` | **absent** : endormir et réveiller un worker prend un verrou et une variable de condition ; un thread extérieur qui entre dans le pool attend sur un verrou | **absent** : verrou global pour partager le travail, thread de battement | non établi (bêta) | absent | impossible sans réécrire leur cœur |
| aucune allocation par tâche (P1, C-2) | offert (essai : 0) | partiel : `join` n'alloue pas (mesuré : 0) ; `scope.spawn` alloue une boîte par tâche (mesuré : 200 par frame) | **alloue** : de 4,3 à 75,7 fois par frame (partie D, machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`) | non établi | **absent** : une tâche asynchrone allouée par lancement | — |
| bandes de priorité comparables entre toutes les files (P1, EX-1) | offert | absent (deux ordres seulement) | absent | absent | absent | des pools séparés : contraire à EX-1 |
| deux familles avec classes par rôle, relues (P1, EX-5, EX-13) | offert | partiel : `spawn_handler` crée les threads, un seul pool | absent | absent | partiel | un pool par famille, sans vol entre eux |
| graphe compilé dont les tâches sont des indices (P1, Q-8) | offert | absent (s'écrit dessus avec `join`) | absent | absent | absent | s'écrit chez nous dans les deux cas |
| rotation bornée en temps, aucune cession du cœur (P1, Apple) | offert | **absent** : 32 cessions du processeur avant de dormir | battement périodique | rotation en temps | — | — |
| threads attachés avec boîte de réception (P2 : thread principal, soumission GPU) | offert | absent | absent | absent | partiel | — |
| tâches bloquantes plafonnées, travaux de fond annulables (P1, P4) | offert | absent | absent | absent | partiel | — |
| emprunter `&mut` le monde pour une étape (portée) | **absent** : remplacé par les emprunts vérifiés à l'exécution (§3.8) | offert | offert | offert | offert | une portée à nous demanderait `unsafe` : refusé (DEC-083) |
| maturité | à écrire (noyau de quelques centaines de lignes, essai fait) | 662 millions de téléchargements | 1,4 million | 3 300, bêta | partie de Bevy | — |

**Capable** : seule notre boucle couvre tous les besoins hors la portée ; la portée a un
remplaçant sûr, mesurable. Une candidate qui n'en couvre pas un ne gagne pas sur sa
seule vitesse (DEC-102). **Rapide** : `prep-ordonnanceur` D mesure `rayon-core` et `chili`
sur quatre charges ; leurs chiffres deviennent la **barre** que le banc annoncé
`bench/ordonnanceur` impose à notre boucle. **Mesurée** (machine de mesure seulement, commit mesuré `51bdf39`, versé en `6312072`,
sous charge étrangère, §3.25 point 7) : `rayon-core` avec `join`, **0 allocation**, **79,8 % (D1) et
82,4 % (D2) d'efficacité à 8 threads** ; ses allocations viennent de `scope` (200 par frame), pas de
`join` ; `chili` alloue de 4,3 à 75,7 fois par frame. La barre est donc chiffrée, dans le même harnais (au moins aussi bien que
la meilleure, au p50 et au p99, avec zéro allocation). Si la barre n'est pas tenue après
l'implémentation, un amendement rouvre le choix. **Réversible** : aucune autre crate ne
voit les files, les workers ni le sommeil ; les autres designs ne voient que `Scheduler`,
`AttachedThread`, `FrameTask`, `TaskContext`, `TaskKind`, `WorkerLocal` et les tickets.
Passer à une bibliothèque ne toucherait que l'intérieur de `t3dd_tasks`, avec deux
limites écrites : l'arène deviendrait locale au thread (forme C de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`), et les
bandes se feraient par plusieurs pools.

### Les autres choix

| Choix | Candidates (lues le 2026-11-17) | Retenue, et pourquoi | Ce que changer toucherait |
|-------|----------------------------------|----------------------|---------------------------|
| poser la classe d'un thread | `gdt-cpus` 0.2606.1 (cinq classes et le tourniquet, interface sûre, topologie sur trois systèmes) ; `qos-threads` 0.1.3 (deux classes seulement : initiée et utilitaire) ; `thread-priority` 3.1.1 (priorités POSIX seulement : sortirait le thread des classes) ; `dispatch2` 0.3.1 (sa fonction de classe est `unsafe`) ; `objc2-foundation` `NSThread::setQualityOfService` (sans effet sur un thread lancé : essai) | **`gdt-cpus`** : la seule qui pose les cinq classes derrière une interface sûre, et lit aussi la topologie sous Linux et Windows (sinon : lire `/sys` à la main, et sous Windows des appels `unsafe`). **Ce qu'elle n'offre pas** (source 0.2606.1 lu) : sous Linux, rien d'autre que la gentillesse (ni `uclamp`) ; sous Windows, rien d'autre que la priorité de thread (ni mode « Eco ») ; `current_affinity` lit le masque du **thread**, et sous Windows un seul groupe de 64 processeurs ; l'affinité dure ne traverse pas les groupes (l'affinité souple, si). Ce design s'en tient à ce qu'elle offre (§3.3, §3.4) ; le reste est pesé en « Frontières non Rust » | l'intérieur de `apply_class_to_current_thread` et de `read_topology` (`t3dd_topology`) |
| relire la classe (EX-13) | `objc2-foundation` 0.3.2 `NSThread::currentThread().qualityOfService()` (fonction sûre ; essai : relecture exacte) ; `gdt-cpus` (rend ce qui a été demandé, ne relit pas) ; priorité POSIX par `thread-priority` (toujours 31 : ne relit rien) ; aucune autre trouvée | **`objc2-foundation`** ; P2 tirera `objc2` de toute façon pour Metal et la fenêtre | l'intérieur de `current_thread_class` |
| lire les clés de topologie propres aux systèmes d'Apple (cœurs disponibles, caches par niveau ; macOS, iOS, iPadOS, §3.23 point 10) | `sysctl` 0.7.1 (déjà retenue par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) ; `gdt-cpus` | **les deux** : `gdt-cpus` pour la structure, `sysctl` pour `logicalcpu` (disponibles) et les caches par niveau | l'intérieur de `read_topology` |
| état d'énergie | `objc2-foundation` `NSProcessInfo` (`isLowPowerModeEnabled`, `thermalState` : fonctions sûres, essai) | **retenue** | l'intérieur de `read_energy_state` |
| file globale | `crossbeam-queue` `ArrayQueue` (fixe, sans allocation après création ; sous forte dispute, son attente finit par céder le processeur, lu dans `crossbeam-utils` 0.8.23) ; `crossbeam-deque` `Injector` (un bloc alloué tous les 63 éléments) | **`ArrayQueue`**, par le `BoundedQueue` de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; la cession sous dispute est mesurée (`prep-ordonnanceur` C3) ; repli si elle coûte trop : une file bornée à nous sur `AtomicU64`, en Rust sûr | l'intérieur de `BoundedQueue` |
| file locale de vol | `crossbeam-deque` `Worker` (grandit et rétrécit en allouant) ; la nôtre, fixe, sur `AtomicU64` | **la nôtre** : zéro allocation garantie, rien de `unsafe` (essai) ; `prep-ordonnanceur` C donne le temps de `crossbeam-deque` comme barre | un module de `t3dd_tasks` |
| sommeil et réveil | `std::thread::park`/`unpark` ; `crossbeam-utils` `Parker` (verrou et condition) ; `parking_lot_core` (verrou de la plateforme sous macOS) | **la bibliothèque standard** : sans verrou (§3.9) | un module de `t3dd_tasks` |
| emprunts vérifiés à l'exécution dans l'ECS | `atomic_refcell` 0.1.14 (essai : refus sans attente) ; `RwLock::try_read`/`try_write` de la bibliothèque standard (sans attente aussi, mais c'est un verrou par son nom et son type) | **`atomic_refcell`**, acceptée par `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` (déclarée au `Cargo.toml` racine par la passe `core-L0b` ; reprise par `ordonnanceur-L0` dans les manifestes des deux crates) | l'intérieur du stockage de l'ECS |
| vérification des files sans verrou | `loom` (vérificateur de modèle des entrelacements), en dépendance de test seulement | **retenue**, 0.7.3, en dépendance de développement seulement (tests de la file fixe, du protocole de sommeil, du cache de graphes, de la libération des anciens graphes ; §12). Ce vérificateur rend une barrière `SeqCst` plus forte que la règle du langage : pour un protocole qui tient par ses barrières, la preuve à la main, écrite avec les seules règles de C++20, fait foi, et le modèle garde ce qu'il prouve sans cette force, et la recherche des fautes, qui sont toujours réelles (amendement [`031-les-retouches-de-la-conformite-de-la-tache-d-amorcage`](amendements/031-les-retouches-de-la-conformite-de-la-tache-d-amorcage.md) point 37) ; chaîne contrôlée (tableau suivant) ; déclarée une fois, par la section « Foundation » de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`, et reprise ici par `workspace = true` | tests seulement |

La licence se contrôle sur toute la chaîne, avec les options retenues (DEC-061). Résolu le
2026-11-17 dans un projet d'essai hors du dépôt, toolchain 1.99.1 ; `cargo deny` 0.21.0
avec le `deny.toml` du dépôt : **bans ok, licenses ok, sources ok**, 38 paquets toutes
cibles (avec `bumpalo`, `crossbeam-queue` et `sysctl` déjà retenues par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).

| Dépendance | Version | Options activées | Licence | Licences tirées par sa chaîne | Verdict |
|------------|---------|------------------|---------|-------------------------------|---------|
| `gdt-cpus` | 0.2606.1 | `default-features = false` | MIT OR Apache-2.0 | `bitflags` ; `libc` (Linux, macOS) ; `windows` 0.62.2 et sa famille (Windows) ; `raw-cpuid` (x86-64) : toutes dans la liste blanche | admise |
| `objc2-foundation` (systèmes d'Apple, `cfg(target_vendor = "apple")`, amendement [`001-les-dependances-propres-a-macos-et-le-mode-d-economie`](amendements/001-les-dependances-propres-a-macos-et-le-mode-d-economie.md)) | 0.3.2 | `default-features = false`, `std`, `NSThread`, `NSObjCRuntime`, `NSProcessInfo` | MIT | `objc2` 0.6.5, `objc2-encode` 4.1.0 (MIT) | admise |
| `objc2` (systèmes d'Apple, `cfg(target_vendor = "apple")`, amendement [`001-les-dependances-propres-a-macos-et-le-mode-d-economie`](amendements/001-les-dependances-propres-a-macos-et-le-mode-d-economie.md)) | 0.6.5 | `std` | MIT | `objc2-encode` | admise |
| `sysctl` (systèmes d'Apple que la crate porte : `cfg(any(target_os = "macos", target_os = "ios", target_os = "tvos", target_os = "visionos"))`, comme `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` §10, amendement 1) | 0.7.1 | défaut | MIT | contrôlée par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | admise |
| `crossbeam-queue` | 0.3.14 | défaut | MIT OR Apache-2.0 | `crossbeam-utils` | admise (par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| `thread-priority` (Linux, Android, iOS : `SCHED_IDLE` et la politique la plus basse des fils de préparation, amendement [`072-la-fenetre-de-preparation-et-les-fils-de-preparation`](amendements/072-la-fenetre-de-preparation-et-les-fils-de-preparation.md) point 4 ter, amendement [`076-ce-que-le-code-de-taches-pret-de-preparation-precise-de-15`](amendements/076-ce-que-le-code-de-taches-pret-de-preparation-precise-de-15.md)) | `=3.1.1` | défaut | MIT | `libc`, `bitflags`, `log`, `cfg-if`, `rustversion` ; `windows` 0.62.2 (Windows, déjà là par `gdt-cpus`) : dans la liste blanche | admise (déjà prise par `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` pour la classe du conducteur) |
| `atomic_refcell` (pour `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md`) | 0.1.14 | défaut | Apache-2.0 OR MIT | aucune | admise |
| `rustix` (seconde passe ; Linux seulement, `[target.'cfg(target_os = "linux")'.dependencies]`) | 1.1.6 | `default-features = false`, `thread`, `std` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT (docs.rs, lu le 2026-11-18) | `bitflags`, `linux-raw-sys` (même licence), `libc`, `errno` : liste blanche d'après leurs pages ; **résolution et `cargo deny` à refaire par `core-L0b`** (aucun `cargo` lancé par cette passe) | admise sous réserve de ce contrôle ; la marge de minuterie des threads de service (§3.23, point 5) ; peut-être déjà tirée par une autre dépendance, `core-L0b` le dira |
| `allocation-counter` (feature `allocation-probe`, tests seulement) | 0.8.1 | aucune | MIT/Apache-2.0 | aucune | admise (par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) |
| `loom` (dépendance de développement) | 0.7.3 | défaut | MIT | `generator` 0.8.12 (MIT/Apache-2.0), `scoped-tls` (MIT/Apache-2.0), `tracing` et `tracing-subscriber` 0.3.23 (MIT), `matchers`, `sharded-slab`, `nu-ansi-term` (MIT), `regex-automata`, `regex-syntax`, `thread_local`, `smallvec` (MIT OR Apache-2.0), famille `windows` (MIT OR Apache-2.0) : `cargo deny` 0.21.0 du 2026-11-17, même `deny.toml`, 70 paquets avec elle : **bans ok, licenses ok, sources ok** | admise, tests seulement |

Aucun écart à la stack imposée : elle n'impose rien pour l'ordonnanceur.

### Frontières non Rust

**Aucune crate-frontière demandée par ce design.**

Recherche faite le 2026-11-17 (DEC-083), pour chaque appel au système dont l'ordonnanceur
a ou aurait besoin :

| Appel | Pistes cherchées (sources lues, date) | Résultat |
|-------|----------------------------------------|----------|
| poser la classe du thread courant | registre de Cargo : `gdt-cpus` (https://crates.io/crates/gdt-cpus, source 0.2606.1), `qos-threads` (https://crates.io/crates/qos-threads, 0.1.3), `thread-priority` (3.1.1), `dispatch2` (0.3.1), `objc2-foundation` (0.3.2) ; documentation d'Apple (§8) | **`gdt-cpus`, interface sûre** : aucune frontière |
| relire la classe | mêmes pistes, essai compilé | **`objc2-foundation`, fonction sûre** : aucune frontière |
| lire la topologie et l'état d'énergie | `sysctl` 0.7.1, `gdt-cpus`, `objc2-foundation` `NSProcessInfo` | interfaces sûres : aucune frontière |
| poser l'étiquette d'affinité | aucune bibliothèque à interface sûre trouvée (`gdt-cpus` dit, dans son source, que l'épinglage n'est pas pris en charge sous Apple Silicon et ne pose pas l'étiquette) | **non utilisée** : l'en-tête du système la dit expérimentale ; son effet n'est pas établi (spec 6.9) ; aucun besoin en P1 |
| numéro du cœur courant | aucune interface sûre trouvée | **non utilisé** : sans épinglage, un numéro ne dit rien d'utile (§3.3) ; `prep-ordonnanceur` A reconnaît le type de cœur à la vitesse, sans lui |
| décalage relatif libre dans une classe | `gdt-cpus` n'offre que 0 et −4 (interactive) | **non utilisé** en P1 ; à demander si une mesure le justifie |
| politique de contrainte de temps, groupe de travail du système | aucune interface sûre trouvée | **hors de P1** : l'audio (P6b) en aura besoin ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` fera le dossier |
| s'abonner aux notifications de mode d'énergie et d'état thermique (macOS) | `objc2-foundation` 0.3.2 (source lue : les deux noms de notification existent, mais `addObserverForName_object_queue_usingBlock` et `addObserver_selector_name_object` sont `unsafe`) ; registre de Cargo et recherche sur le web du 2026-11-17 (liaisons de bas niveau seulement) | **non utilisé** : la relecture au point de service suffit et ne coûte aucun réveil (§3.15) ; une crate-frontière se demanderait seulement si une mesure montrait qu'un changement d'énergie doit être suivi plus vite qu'à la frontière suivante |
| borne d'utilisation d'un thread sous Linux (`uclamp`, champs de `sched_setattr`) | `gdt-cpus` 0.2606.1 (source lue : ne pose que la gentillesse, aucune occurrence de `uclamp`) ; recherche sur le web du 2026-11-17 : aucune bibliothèque à interface sûre dédiée ; `uapi` 0.2.13 expose l'appel brut (https://rust-digger.code-maven.com/src/uapi-0.2.13/tests/sched4.rs) ; `zerodds-rt-linux` 1.0.0-rc.3 enferme ses appels dans un module `unsafe` sans que la prise en charge de `uclamp` soit établie (https://docs.rs/crate/zerodds-rt-linux/1.0.0-rc.3/source/src/syscalls.rs) ; `preempt-rt` renvoie à `libc::sched_setattr` (https://docs.rs/crate/preempt-rt/0.4.3/source/src/lib.rs) ; référence du noyau : https://man.he.net/man2/sched_setattr | **non utilisé** : il faudrait une crate-frontière (`sched_setattr` par `libc`), pour un effet que l'on ne peut pas mesurer ici (Linux n'est pas exécutable) ; DEC-083 ne l'admet qu'en dernier recours, mesure à l'appui ; l'affinité au niveau rapide (§3.4) oriente le placement sans elle. À rouvrir avec une machine Linux à deux niveaux, si le banc « affinité » montre qu'elle ne suffit pas |
| mode « Eco » d'un thread sous Windows (`SetThreadInformation`, `ThreadPowerThrottling`) | `gdt-cpus` (source lue : seulement `SetThreadPriority`) ; recherche sur le web du 2026-11-17 : `win32-ecoqos` 0.6.0 enveloppe l'appel, mais par numéro de thread du système, avec un appel `unsafe` à l'intérieur et sans audit connu (https://docs.rs/win32-ecoqos/0.6.0/src/win32_ecoqos/thread.rs.html) ; documentation de l'appel : https://learn.microsoft.com/windows/win32/api/processthreadsapi/nf-processthreadsapi-setthreadinformation | **non utilisé en P1** : Windows n'est pas exécutable ici ; `win32-ecoqos` est la première candidate à peser (DEC-102 : capable, rapide, réversible) quand une machine Windows permettra d'en mesurer l'effet ; aucune crate-frontière demandée |
| unités permises au processus (masque, quota) | `std::thread::available_parallelism` (bibliothèque standard : masque et quotas cgroup v1 et v2 sous Linux, documentation au commit `58cf8f9c35`) ; `gdt-cpus` `current_affinity` (Linux, Windows) | interfaces sûres : aucune frontière |
| **seconde passe** : drapeaux « alloué à un autre processus » des ensembles de processeurs (Windows) | recherche du 2026-11-18 : `windows`/`windows-sys` (`GetSystemCpuSetInformation`, `unsafe`) ; `windows-topology-sys` 0.2.0 (MIT, interface sûre, ne rend pas ces drapeaux, Windows 11 au moins, https://docs.rs/windows-topology-sys) ; le code de Firefox (C++, lu par résumé de recherche) | **absent en P1**, dit ; à la crate-frontière de Windows de P2 (§3.23) |
| **seconde passe** : nœuds mémoire sous Windows | `windows-topology-sys` 0.2.0 (même page) | **écartée comme défaut** (plancher Windows 11 et Windows Server 2025, échec au chargement ailleurs) ; un seul nœud supposé et dit en P1 |
| **seconde passe** : session de conseil de performance (Android) | `ndk` 0.9.0 (aucun module de conseil, https://docs.rs/ndk/latest/ndk/) ; en-tête C du NDK | **hors de P1** : la cale est vide ; P2/P7 feront le dossier DEC-083 |
| **seconde passe** : marge de minuterie d'un thread (Linux) | `rustix` 1.1.6, `thread::set_current_timer_slack`, fonction sûre (https://docs.rs/rustix/latest/rustix/thread/fn.set_current_timer_slack.html) ; `nix` (`sys::prctl::set_timerslack`) | **`rustix`, interface sûre** : aucune frontière |
| **seconde passe** : classe temps réel du son (groupe de travail d'Apple, MMCSS, rtkit, FIFO) | étude `etude-audio.md` §2.1 : `audio_thread_priority` (MPL-2.0, refusée par DEC-061) ; `thread-priority` 3.1.1 (MIT, couverture non établie) | **hors de P1** : la classe et son refus visible seulement ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` (P6b) fait le dossier |
| **seconde passe** : état d'énergie et de chaleur sous Windows et Android | aucune bibliothèque à interface sûre relevée par l'étude ni par cette passe | **absent en P1**, dit par `task.topology.get` ; P2 (Windows) et P7 (Android) |

Bibliothèques retenues qui contiennent du `unsafe` :

| Bibliothèque | Ce qui la rend digne de confiance |
|--------------|-----------------------------------|
| `gdt-cpus` | **jeune** (créée le 22 mai 2025, soit environ dix-huit mois, et 102 373 téléchargements selon le registre de Cargo le 2026-11-17) : c'est un risque (§13). Son `unsafe` est petit et lisible : 16 occurrences dans son module macOS (13 pour les classes et priorités, 3 pour la lecture des clés), chacune commentée ; nous n'en appelons que deux fonctions, enfermées dans `t3dd_topology` |
| `objc2`, `objc2-foundation` | projet de référence des liaisons Apple en Rust, base de `winit` et de l'écosystème Metal ; P2 en dépendra de toute façon |
| `crossbeam-queue`, `crossbeam-utils` | projet crossbeam, base de la concurrence de l'écosystème |
| `atomic_refcell` | 16,7 millions de téléchargements, dépôt de Mozilla (https://github.com/mozilla/atomic_refcell) |
| `sysctl` | retenue par `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; son `unsafe` enveloppe l'appel `sysctlbyname` du système et la conversion des valeurs ; nous n'en lisons que des clés entières par nom, dans `t3dd_topology` et `t3dd_alloc` |
| `loom` | projet Tokio, outil de référence pour vérifier les structures sans verrou en Rust ; tests seulement, jamais dans un binaire livré |
| la bibliothèque standard (`park`, `unpark`) | — |

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **`rayon-core` comme ordonnanceur** | la plus éprouvée ; offre la portée qui laisse emprunter le monde | verrou et condition à chaque sommeil et réveil d'un worker ; un thread extérieur (le conducteur) attend sur un verrou ; `scope.spawn` alloue ; aucune bande de priorité ; 32 cessions du processeur avant de dormir ; la boucle n'est pas à nous, donc l'arène (a) devient locale au thread (§10). Gardée comme barre de vitesse (`prep-ordonnanceur` D) |
| **`chili`, `forte`** | ordonnancement par battement, coût par tâche très bas | `chili` : verrou global pour partager le travail, un thread de battement hors de l'ordonnanceur ; `forte` : en bêta, 3 300 téléchargements. Leur idée (découpage à la demande) est gardée pour plus tard (§8) |
| **Un exécuteur asynchrone** (`bevy_tasks`, `async-executor`, `tokio`) | un modèle connu de l'écosystème | une tâche allouée par lancement ; aucun ordre de priorité ; `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` refuse déjà un exécuteur dans l'hôte |
| **GCD (`dispatch_apply`) par `dispatch2`** | conseillé par Apple, connaît les cœurs | ses threads sont hors de l'ordonnanceur (règle des threads), propre à Apple (rien pour Linux et Windows), aucune bande commune, la boucle n'est pas à nous |
| **Une portée à nous dans une crate-frontière** (effacer la durée de vie d'un emprunt et garantir la jointure, comme le font les bibliothèques de portée) | emprunter le monde sans vérification à l'exécution | `unsafe` pour un gain de quelques opérations atomiques par bloc ; DEC-083 et DEC-086 ne l'admettent qu'en dernier recours, mesure à l'appui : la voie sûre existe et se mesure (§3.8) |
| **`std::thread::scope` à chaque étape** | une portée sans `unsafe` | crée et détruit des threads à chaque étape (un appel au système et une pile par thread et par étape), aucune arène gardée, aucune classe |
| **Les données du monde passées par propriété** (déplacer les colonnes dans les tâches puis les rendre) | sûr, sans emprunt | plusieurs lecteurs d'une même colonne en parallèle exigent un partage, donc un compteur de références ; plus lourd et moins lisible que l'emprunt vérifié |
| **Fibres** | attendre dans une tâche sans bloquer | `unsafe` ou assembleur pour commuter les piles ; l'arène et l'anneau du journal sont liés au thread ; inutile puisque l'attente dans une tâche est interdite (§3.10) |
| **Sur-souscription** (un thread de réserve quand un worker bloque) | tolère le code qui bloque | c'est le défaut `TSK-F5` : plus de threads, commutations, migrations ; ici on n'attend pas dans une tâche |
| **Un thread nommé par rôle avec ses files** | une donnée liée à un thread | deux mondes de files (`TSK-F3`) ; remplacé par le thread attaché dans le même ordre de prise |
| **Priorités POSIX ou tourniquet par défaut** | priorité fixe, sans décroissance | sort le thread des classes pour de bon, et la classe est le seul levier documenté vers les cœurs ; gardé comme réglage, mesuré (`prep-ordonnanceur` A) ; le mainteneur a gardé la classe du système par défaut (question 2, DEC-108) |
| **Épingler les threads** | placement garanti | rien de documenté ne l'offre sous macOS (spec 6.9) ; conçu pour Linux et Windows seulement |
| **Une file globale unique, sans files locales** | la plus simple | dispute de tous les workers sur la même ligne à chaque tâche |
| **Des files qui grandissent** (`crossbeam-deque`) | jamais pleines | allouent en régime établi ; une file fixe avec débordement vers la file globale, puis la règle par poseur de §3.6, ne perd rien |
| **Recompiler le graphe à chaque frame** | aucune gestion de version | allocations et tri à chaque frame : le défaut `TSK-F2` en pire |
| **Remettre à zéro tous les compteurs du graphe à chaque frame** | simple | un passage sur tous les nœuds par frame ; chaque nœud remet les siens en finissant, sans coût de plus |
| **Liste des dormeurs sous verrou** | simple | un verrou sur le chemin du réveil ; remplacé par un masque atomique |
| **Une rotation en nombre d'itérations** | sans lecture d'horloge | sa durée dépend du cœur et de sa fréquence (`TSK-F11`, CL-16) ; bornée en temps ici |
| **Le vol par groupe de cache sous macOS** | localité des données | rien ne relie un worker à un groupe sans épinglage ; inutile sous macOS, conçu ailleurs |
| **Un thread minuteur dédié** | simple | un thread de plus, qui se réveille ; remplacé par le gardien du temps (§3.9) |
| **Prêter l'entrée possédée aux participants** (première passe : un emprunt partagé par participant et par exécution, le dernier qui rend dépose) | une seule entrée pour tout le graphe | essai `lend-essai` : en gardant l'emprunt jusqu'au repos, le retour d'une étape attend la fin d'un lot d'une autre exécution ; en le rendant à chaque changement d'exécution, il n'attend plus (essai, pas une mesure), mais deux opérations atomiques partagées par changement restent, et il n'offre toujours pas `&mut` ; remplacé par la forme commune de §3.8 |
| **La possession partagée du monde tenue par la boucle des workers** (`docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.9, texte actuel) | une seule copie par worker | la boucle devrait connaître chaque monde et le renouveler à chaque installation ; tenue par le nœud de système depuis la liaison de son graphe, elle ne coûte rien de plus et la boucle reste ignorante du monde (§13) |
| **Une part fixe des cœurs par niveau** (« niveau 0 → frame, niveaux suivants → service », première passe) | simple sur la machine de mesure | sur une machine à 2 cœurs rapides et 8 lents, deux workers pour l'image et six cœurs sans emploi ; sur trois niveaux, les gros cœurs du niveau 1 au fond ; remplacée par la règle sur les unités permises et la capacité (§3.3) |
| **Compter tous les cœurs de la machine** (ou `available_parallelism` seul, partout) | une seule lecture | un conteneur, un masque, une machine virtuelle ou un quota donnent moins de cœurs au processus que la machine n'en a ; et sous Windows au-delà de 64 processeurs, ce nombre peut être faux dans les deux sens (§3.3) |
| **Un plafond de workers de service tiré des puces Apple** (4, première passe) | correspond à la machine de mesure | une valeur supposée du matériel (DEC-105) ; remplacé par la règle |
| **Un nombre de rotation par plateforme** | aucune mesure au démarrage | ne suit ni la fréquence, ni la machine virtuelle, ni le mode d'énergie ; remplacé par l'étalonnage au démarrage, avec repli (§3.9) |
| **Poser tous les lots d'un nœud d'un coup** (première passe) | le plus simple | à 64 participants, un nœud remplit une file ; à 256, il déborde à chaque nœud ; remplacé par la plage coupée à la demande (§3.7) |
| **Évaluer les plans des racines chez le conducteur** (seconde passe) | un pas vide finissait sans réveiller personne | le conducteur paierait un temps qui croît avec le nombre de systèmes, et sa borne de cycle ne tiendrait plus ; inutile : la racine d'un pas est un nœud exclusif, une piste immobile s'endort, et l'enchaînement ramène un pas vide à un seul réveil par lot (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.7, §3.7 ici) |
| **Fusionner à la compilation les nœuds exclusifs voisins** (repli de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) | une barrière de moins quand aucun nœud parallèle ne les sépare | ne couvre pas le cas fréquent — des nœuds parallèles existent mais leurs plans valent zéro ce pas-ci — ; fait perdre le nom de chaque section dans les bilans et les durées ; l'enchaînement par l'emplacement de suite couvre les deux cas sans rien fusionner |
| **« Pas annulé » posé dans l'entrée** (repli de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` pour la pause) | aucun ajout à l'ordonnanceur | les nœuds suivants tournent encore (plans, barrières) une fois par pause ; `EndRun` ne coûte qu'un dépôt et ne demande rien aux autres nœuds |
| **`arc-swap` pour remplacer un graphe installé** | un échange de pointeur partagé sans verrou, éprouvé | une dépendance de plus, à `unsafe` interne, pour un échange qui n'a lieu qu'à l'installation ; la dernière référence pourrait tomber sur un worker et libérer le graphe dans une frame ; remplacée par la cellule d'emplacement, le cache par participant et la libération par une tâche de service (§3.7) |
| **Exécuter sur place toute tâche qui ne trouve pas de place** (passe précédente) | jamais d'attente, jamais de perte | le conducteur aurait exécuté une relecture de topologie, un worker de frame une tâche bloquante ; une boîte pleine perdait le lot d'un nœud lié ; remplacé par une règle par poseur et par bande, et une place réservée à l'installation pour les nœuds liés (§3.6) |
| **Traduire les classes par `uclamp` (Linux) et le mode « Eco » (Windows)** (passe précédente) | orienter vers les gros ou les petits cœurs comme la classe le fait sous macOS | `gdt-cpus` ne les offre pas ; il faudrait une crate-frontière pour un effet non mesurable ici (DEC-083) ; remplacé par l'affinité au niveau rapide (§3.4) |
| **Un port de fin en `&'static`** (seconde passe) | aucun compteur | une donnée statique (un seul moteur par processus) ou une fuite volontaire, interdite ; remplacé par l'inscription une fois en possession partagée (§3.8) |
| **Un réglage `task.topology.override`** (seconde passe) | décrire une autre machine sans passer par les réglages | deux façons de mentir au moteur sur la machine, dont l'une échapperait aux défauts dérivés ; remplacé par les faits donnés de `reglages.md` (§3.21) |
| **S'abonner aux notifications d'énergie par une crate-frontière** | apprendre le changement à l'instant | `unsafe` pour gagner au plus une frontière de frame ; la relecture au point de service ne coûte aucun réveil (§3.15) |
| **Une cinquième bande pour le fond des PNJ** (tuiles, chemins ; étude `etude-pnj-navigation.md` §8) (seconde passe) | un chemin urgent passerait devant un chargement | chaque bande coûte une lecture de masque à chaque recherche de chaque participant (§3.6) ; une voie de la bande `Deferred` ordonne et borne ces travaux, l'annulation les retire (§3.23, point 9) |
| **Épingler les workers sous Android** (seconde passe) | le placement de Linux | Google le déconseille : le système déplace les threads selon la charge ; le conseil de performance est la voie (§3.23, points 2 et 3) |
| **Lire les nœuds mémoire de Windows par `windows-topology-sys`** (seconde passe) | interface sûre, MIT | plancher Windows 11 et Windows Server 2025, échec au chargement ailleurs (sa documentation) : un moteur qui ne démarre plus sur un Windows plus ancien ; gardée pour P2 derrière une détection |
| **Une version GPU pour tout nœud** (seconde passe, DEC-173) | plus de travail que le répartiteur peut déplacer | la simulation qui doit être identique d'une machine à l'autre reste sur le processeur (DEC-173, DEC-174) : refusée sur un nœud au déterminisme exigé |
| **`audio_thread_priority` pour la classe du son** (seconde passe) | la bibliothèque que `cpal` emploie | MPL-2.0, refusée (DEC-061) ; la classe est écrite ici, sa pose par `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/010-audio-sommaire-et-validation.md` en P6b, après sa recherche (DEC-083) |
| **La tolérance des minuteurs par le système sous macOS et Windows** (seconde passe) | le système regroupe lui-même les réveils | appels `unsafe` seulement (`dispatch2`, `SetWaitableTimerEx`) ; notre gardien du temps regroupe les minuteurs à tolérance, sur toutes les plateformes (§3.23, point 5) |

## 12. Plan de tests et de mesures
[12-01-12-plan-de-tests-et-de-mesures.md](011-ordonnanceur-plan-de-tests-et-de-mesures.md)
## 13. Écarts, risques, questions ouvertes
[13-01-13-ecarts-risques-questions-ouvertes.md](012-ordonnanceur-ecarts-risques-questions-ouvertes.md)
### Préparation de la validation sans les mesures (DEC-223, 2026-11-19)
[13-01-13-ecarts-risques-questions-ouvertes.md](012-ordonnanceur-ecarts-risques-questions-ouvertes.md)
### Quatrième passe d'amendement (2026-11-19) : relecture de cohérence, ce qui a changé, et où
[13-01-13-ecarts-risques-questions-ouvertes.md](012-ordonnanceur-ecarts-risques-questions-ouvertes.md)
### Troisième passe d'amendement (2026-11-18) : ce qui a changé, et où
[13-01-13-ecarts-risques-questions-ouvertes.md](012-ordonnanceur-ecarts-risques-questions-ouvertes.md)
### Seconde passe d'amendement (2026-11-18) : ce qui a changé, et où
[13-01-13-ecarts-risques-questions-ouvertes.md](012-ordonnanceur-ecarts-risques-questions-ouvertes.md)
### Multijoueur par défaut (DEC-136, 2026-11-18) : ce qui a changé, et où
[13-01-13-ecarts-risques-questions-ouvertes.md](012-ordonnanceur-ecarts-risques-questions-ouvertes.md)
### Réponses du mainteneur (2026-11-17) : ce qui a changé, et où
[13-02-p1-reponses-du-mainteneur-2026-11-17-ce.md](013-ordonnanceur-reponses-du-mainteneur-2026-11-17-ce.md)
## 14. Découpage en lots

[14-ix-14-decoupage-en-lots.md](015-ordonnanceur-decoupage-en-lots.md)

## 15. Précisions apportées par les lots

Les précisions sont rangées en sections amendement [`001-les-dependances-propres-a-macos-et-le-mode-d-economie`](amendements/001-les-dependances-propres-a-macos-et-le-mode-d-economie.md) à amendement [`083-le-graphe-d-un-essai-compile-et-les-traits-de-la-famille`](amendements/083-le-graphe-d-un-essai-compile-et-les-traits-de-la-famille.md), une par ancien amendement, dans l'ordre où elles ont été écrites. Là où une section dit autre chose qu'une section plus ancienne ou que les §1 à §14, la plus récente fait foi. L'index dit en une ligne ce que porte chaque fichier :

| Fichier | Sections | Lignes |
|---|---|---|

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-11-19
- Décision et remarques : validé par le mainteneur, questionnaire du 2026-11-19 (DEC-225) ; lignes écrites à sa demande par l'agent qui conduit. Les points « à trancher par la mesure » gardent leur défaut jusqu'à leur mesure (DEC-223).

Précisions écrites par les lots (amendement [`001-les-dependances-propres-a-macos-et-le-mode-d-economie`](amendements/001-les-dependances-propres-a-macos-et-le-mode-d-economie.md) à amendement [`083-le-graphe-d-un-essai-compile-et-les-traits-de-la-famille`](amendements/083-le-graphe-d-un-essai-compile-et-les-traits-de-la-famille.md)). Une ligne par validation, recopiée de l'en-tête de l'ancien texte ; « ancien amendement » donne la correspondance avec les anciens renvois.

**Choix du mainteneur (2026-12-20) : chaque ligne de ce registre garde en clair ce qu'elle a validé.** Les anciennes précisions sont supprimées. Une ligne qui en nommait une dit son sujet en mots, sans lien ni numéro de précision.


- 2026-11-19 : amendement [`001-les-dependances-propres-a-macos-et-le-mode-d-economie`](amendements/001-les-dependances-propres-a-macos-et-le-mode-d-economie.md) (ancien amendement 1) : validé par DEC-227.
- 2026-11-20 : amendement [`002-ce-que-le-lot-l0-a-trouve`](amendements/002-ce-que-le-lot-l0-a-trouve.md) (ancien amendement 2) : validé par DEC-233 et DEC-234.
- 2026-11-20 : amendement [`003-ce-que-le-lot-l1-a-trouve`](amendements/003-ce-que-le-lot-l1-a-trouve.md) (ancien amendement 3) : validé par DEC-233.
- 2026-11-20 : amendement [`004-ce-que-la-conformite-de-l1-a-trouve`](amendements/004-ce-que-la-conformite-de-l1-a-trouve.md) (ancien amendement 4) : validé par DEC-233.
- 2026-11-23 : amendement [`005-ce-que-l-ecriture-de-l2-a-trouve`](amendements/005-ce-que-l-ecriture-de-l2-a-trouve.md) (ancien amendement 5) : validé par DEC-233.
- 2026-11-23 : amendement [`006-la-relecture-de-l2-premier-tour`](amendements/006-la-relecture-de-l2-premier-tour.md) (ancien amendement 6) : validé par DEC-233.
- 2026-11-23 : amendement [`007-la-relecture-de-l2-second-tour`](amendements/007-la-relecture-de-l2-second-tour.md) (ancien amendement 7) : validé par DEC-233.
- 2026-11-23 : amendement [`008-les-corrections-du-second-tour-de-l2`](amendements/008-les-corrections-du-second-tour-de-l2.md) (ancien amendement 8) : validé par DEC-233.
- 2026-11-23 : amendement [`009-le-protocole-de-recherche-et-de-sommeil-ecrit-une-fois`](amendements/009-le-protocole-de-recherche-et-de-sommeil-ecrit-une-fois.md) (ancien amendement 9) : validé par DEC-233.
- 2026-11-23 : amendement [`010-le-cinquieme-passage-de-conformite-de-l2`](amendements/010-le-cinquieme-passage-de-conformite-de-l2.md) (ancien amendement 10) : validé par DEC-233.
- 2026-11-23 : amendement [`011-le-septieme-passage-de-conformite-de-l2`](amendements/011-le-septieme-passage-de-conformite-de-l2.md) (ancien amendement 11) : validé par DEC-233.
- 2026-11-23 : amendement [`012-le-debut-de-l3-le-graphe`](amendements/012-le-debut-de-l3-le-graphe.md) (ancien amendement 12) : validé par DEC-233.
- 2026-11-24 : amendement [`013-l-ecriture-de-l3`](amendements/013-l-ecriture-de-l3.md) (ancien amendement 13) : validé par DEC-233.
- 2026-11-24 : amendement [`014-la-relecture-de-l3-premier-tour`](amendements/014-la-relecture-de-l3-premier-tour.md) (ancien amendement 14) : validé par DEC-233.
- 2026-11-24 : amendement [`015-les-corrections-du-premier-tour-de-l3`](amendements/015-les-corrections-du-premier-tour-de-l3.md) (ancien amendement 15) : validé par DEC-233.
- 2026-11-24 : amendement [`016-la-relecture-de-l3-second-tour`](amendements/016-la-relecture-de-l3-second-tour.md) (ancien amendement 16) : validé par DEC-233.
- 2026-11-24 : amendement [`017-les-corrections-du-second-tour-de-l3`](amendements/017-les-corrections-du-second-tour-de-l3.md) (ancien amendement 17) : validé par DEC-233.
- 2026-11-24 : amendement [`018-la-relecture-de-l3-troisieme-tour`](amendements/018-la-relecture-de-l3-troisieme-tour.md) (ancien amendement 18) : validé par DEC-233.
- 2026-11-24 : amendement [`019-la-relecture-des-essais-de-l3`](amendements/019-la-relecture-des-essais-de-l3.md) (ancien amendement 19) : validé par DEC-233.
- 2026-11-24 : amendement [`020-la-conformite-de-l3`](amendements/020-la-conformite-de-l3.md) (ancien amendement 20) : validé par DEC-233.
- 2026-11-24 : amendement [`021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2`](amendements/021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2.md) (ancien amendement 21) : validé par DEC-233.
- 2026-11-24 : amendement [`022-l-ecriture-de-l4`](amendements/022-l-ecriture-de-l4.md) (ancien amendement 22) : validé par DEC-233.
- 2026-11-24 : amendement [`023-la-relecture-de-l4-zone-a-travaux-de-fond-et-branchement`](amendements/023-la-relecture-de-l4-zone-a-travaux-de-fond-et-branchement.md) (ancien amendement 23) : validé par DEC-233.
- 2026-11-24 : amendement [`024-la-relecture-de-l4-zone-b-voies-minuteurs-gardien-du-temps`](amendements/024-la-relecture-de-l4-zone-b-voies-minuteurs-gardien-du-temps.md) (ancien amendement 24) : validé par DEC-233.
- 2026-11-25 : amendement [`025-l-ecriture-de-l5`](amendements/025-l-ecriture-de-l5.md) (ancien amendement 25) : validé par DEC-233.
- 2026-11-26 : amendement [`026-l-audit-tout-est-reglable-du-code-fusionne`](amendements/026-l-audit-tout-est-reglable-du-code-fusionne.md) (ancien amendement 26) : validé par DEC-233 et DEC-236.
- 2026-11-27 : amendement [`027-l-ecriture-de-la-facade-core-l7a`](amendements/027-l-ecriture-de-la-facade-core-l7a.md) (ancien amendement 27) : validé par DEC-233.
- 2026-11-29 : amendement [`028-les-arrets-de-l-auteur-de-core-l6-la-crate-des-modules`](amendements/028-les-arrets-de-l-auteur-de-core-l6-la-crate-des-modules.md) (ancien amendement 28) : validé par DEC-233.
- 2026-11-29 : amendement [`029-la-tache-d-amorcage-par-worker-demandee-par-la-carte`](amendements/029-la-tache-d-amorcage-par-worker-demandee-par-la-carte.md) (ancien amendement 29) : validé par DEC-233.
- 2026-11-29 : amendement [`030-le-contrat-des-modules-repris-l-ordonnanceur-note-le-nom`](amendements/030-le-contrat-des-modules-repris-l-ordonnanceur-note-le-nom.md) (ancien amendement 30) : validé par DEC-233.
- 2026-11-29 : amendement [`031-les-retouches-de-la-conformite-de-la-tache-d-amorcage`](amendements/031-les-retouches-de-la-conformite-de-la-tache-d-amorcage.md) (ancien amendement 31) : validé par DEC-233.
- 2026-11-30 : amendement [`032-la-conformite-du-lot-p1-tasks-ecarts-controle`](amendements/032-la-conformite-du-lot-p1-tasks-ecarts-controle.md) (ancien amendement 32) : validé par DEC-233 après sa conformité.
- 2026-11-30 : amendement [`033-garder-de-quoi-revenir-la-ou-cela-coute-peu`](amendements/033-garder-de-quoi-revenir-la-ou-cela-coute-peu.md) (ancien amendement 33) : validé par DEC-233 et DEC-270 après sa conformité.
- 2026-11-30 : amendement [`034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot`](amendements/034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot.md) (ancien amendement 34) : validé par DEC-233 et DEC-278 après sa conformité.
- 2026-12-02 : amendement [`035-la-lecture-publique-du-fil-appelant-pour-l-image`](amendements/035-la-lecture-publique-du-fil-appelant-pour-l-image.md) (ancien amendement 35) : validé par DEC-233 après sa conformité.
- 2026-12-05 : amendement [`036-l-arret-de-l-ordonnanceur-et-le-registre-des-commandes`](amendements/036-l-arret-de-l-ordonnanceur-et-le-registre-des-commandes.md) (ancien amendement 36) : validé par : DEC-233, avec `core.md` amendement [`029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4`](../001-socle-du-moteur-et-reglages/amendements/029-les-arrets-ouverts-de-core-l7b-apres-son-temps-4.md), le 2026-12-05.
- 2026-12-05 : amendement [`037-une-seule-origine-d-horloge-par-hote`](amendements/037-une-seule-origine-d-horloge-par-hote.md) (ancien amendement 37) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-05, avec les cinq autres amendements du défaut du service à vide, après trois lectures de leur conformité, les corrections de la troisième versées mot pour mot et relues par l'agent qui conduit.
- 2026-12-07 : amendement [`038-le-gardien-du-temps-sur-un-fil-a-lui`](amendements/038-le-gardien-du-temps-sur-un-fil-a-lui.md) (ancien amendement 38) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après deux conformités finales du lot `core-L7b` (`.claude/worktrees/comptes-rendus/conformite/core-L7b-conformite-finale-2026-12-07.md` et `…-finale-2-2026-12-07.md`, tout versé) et sept tours de relecture complète, les dernières retouches faibles relues par lui (DEC-243), à valider après conformité, DEC-233.
- 2026-12-07 : amendement [`039-ce-que-le-code-de-core-l7b-a-rendu-public-dans-t3dd-tasks`](amendements/039-ce-que-le-code-de-core-l7b-a-rendu-public-dans-t3dd-tasks.md) (ancien amendement 39) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après deux conformités finales du lot `core-L7b` (`.claude/worktrees/comptes-rendus/conformite/core-L7b-conformite-finale-2026-12-07.md` et `…-finale-2-2026-12-07.md`, tout versé) et sept tours de relecture complète, les dernières retouches faibles relues par lui (DEC-243).
- 2026-12-06 : amendement [`040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology`](amendements/040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology.md) (ancien amendement 40) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-06, après trois lectures de conformité (`.claude/worktrees/comptes-rendus/conformite/audit-amendements-groupe-1-conformite-2026-12-06.md`, `…-groupe-1-conformite-2-…`, `…-groupe-2-conformite-…`, `audit-amendements-conformite-3-2026-12-06.md`), tout versé, la dernière reprise relue par lui (DEC-243).
- 2026-12-07 : amendement [`041-la-machine-d-une-rangee-donnee-aux-essais-qui-ne-portent`](amendements/041-la-machine-d-une-rangee-donnee-aux-essais-qui-ne-portent.md) (ancien amendement 41) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-07, après la relecture complète des corrections, la conformité courte de la reprise (aucun écart grave ; ses quatre écarts corrigés à `25a1d3cb3`) et `tools/check.sh` complet passé.
- 2026-12-08 : amendement [`042-les-commandes-declarees-interactive-ont-leur-ouvrier`](amendements/042-les-commandes-declarees-interactive-ont-leur-ouvrier.md) (ancien amendement 42) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après trois lectures de conformité (`.claude/worktrees/comptes-rendus/conformite/amendements-attente-conformite-2026-12-07.md`, tout versé) et la lecture par lui de la dernière reprise, l'ordre des opérations du point 5 (h) (DEC-243).
- 2026-12-08 : amendement [`043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs`](amendements/043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs.md) (ancien amendement 43) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après la relecture complète du lot et sa conformité (`.claude/worktrees/comptes-rendus/conformite/p1-audit-ordonnanceur-conformite-2026-12-08.md`, tout versé à `96c5dff00`).
- 2026-12-08 : amendement [`044-un-fil-de-service-endormi-decrit-une-fois`](amendements/044-un-fil-de-service-endormi-decrit-une-fois.md) (ancien amendement 44) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète des tours 13 et suivants, la conformité de la branche et `tools/check.sh`.
- 2026-12-08 : amendement [`045-les-aides-d-essai-de-l-ordonnanceur-telles-que-le-lot-11`](amendements/045-les-aides-d-essai-de-l-ordonnanceur-telles-que-le-lot-11.md) (ancien amendement 45) : validé par : DEC-233, par l'agent qui conduit, le 2026-12-08, après deux tours de relecture complète (les dernières retouches lues par lui, DEC-243), la conformité du lot et `tools/check.sh`.
- 2026-12-08 : amendement [`046-l-ouvrier-de-l-attente-tel-que-le-lot-15-l-ecrit`](amendements/046-l-ouvrier-de-l-attente-tel-que-le-lot-15-l-ecrit.md) (ancien amendement 46) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après quatre tours de relecture complète (les dernières retouches lues par lui, DEC-243), la conformité du lot et `tools/check.sh`.
- 2026-12-08 : amendement [`047-les-essais-de-l-ouvrier-de-l-attente-les-ouvriers-de-service`](amendements/047-les-essais-de-l-ouvrier-de-l-attente-les-ouvriers-de-service.md) (ancien amendement 47) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture complète et la conformité.
- 2026-12-08 : amendement [`048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent`](amendements/048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent.md) (ancien amendement 48) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après la relecture de conformité et ses trois moyens et six mineurs corrigés ; son point 20, ajouté au lot, validé à son tour.
- 2026-12-08 : amendement [`049-le-role-main-prend-une-classe-posee`](amendements/049-le-role-main-prend-une-classe-posee.md) (ancien amendement 49) : validé par l'agent qui conduit le 2026-12-08 (DEC-233), après trois tours de relecture complète, la conformité finale, trois tours de relecture de ses ajouts et les dernières retouches lues par le conducteur.
- 2026-12-09 : amendement [`050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts`](amendements/050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts.md) (ancien amendement 50) : validé par l'agent qui conduit le 2026-12-09 (DEC-233), après deux tours de conformité et leurs corrections (`999ca249e`).
- 2026-12-09 : amendement [`051-le-travail-du-moteur-qu-une-personne-attend-va-a-l-ouvrier`](amendements/051-le-travail-du-moteur-qu-une-personne-attend-va-a-l-ouvrier.md) (ancien amendement 51) : validé par le mainteneur le 2026-12-09, par questionnaire.
- 2026-12-09 : amendement [`052-le-pret-de-priorite-de-l-arret-et-l-aide-de-qui-attend`](amendements/052-le-pret-de-priorite-de-l-arret-et-l-aide-de-qui-attend.md) (ancien amendement 52) : validé par le mainteneur le 2026-12-09, par questionnaire.
- 2026-12-10 : amendement [`053-un-ouvrier-fait-ce-qu-il-garde-avant-de-poser-sa-classe`](amendements/053-un-ouvrier-fait-ce-qu-il-garde-avant-de-poser-sa-classe.md) (ancien amendement 53) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après trois tours de relecture complète (le troisième relu par lui) et la conformité finale du lot, ses retouches relues.
- 2026-12-10 : amendement [`054-un-fil-lit-sa-classe-avant-de-la-changer-pour-la-premiere`](amendements/054-un-fil-lit-sa-classe-avant-de-la-changer-pour-la-premiere.md) (ancien amendement 54) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après la relecture complète, la conformité finale et ses retouches relues, la forme finale mesurée sous charge.
- 2026-12-10 : amendement [`055-une-montee-de-classe-refusee-le-fil-reste-ou-il-est-et-c`](amendements/055-une-montee-de-classe-refusee-le-fil-reste-ou-il-est-et-c.md) (ancien amendement 55) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après deux tours de relecture complète, leurs retouches relues par lui, la conformité finale et ses retouches.
- 2026-12-10 : amendement [`056-les-preparations-du-lancement-sont-du-travail-attendu`](amendements/056-les-preparations-du-lancement-sont-du-travail-attendu.md) (ancien amendement 56) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après trois tours de relecture complète, la conformité finale et ses corrections, sur la décision du mainteneur ci-dessus.
- 2026-12-10 : amendement [`057-un-fil-dedie-qui-travaille-pour-une-personne-qui-attend`](amendements/057-un-fil-dedie-qui-travaille-pour-une-personne-qui-attend.md) (ancien amendement 57) : validé par l'agent qui conduit le 2026-12-10 (DEC-233), après trois tours de relecture complète, la règle de classe passée dans DedicatedSpec sur sa décision, la conformité finale et ses retouches.
- 2026-12-10 : amendement [`058-un-refus-des-classes-d-une-application-pas-d-ouvrier-neuf`](amendements/058-un-refus-des-classes-d-une-application-pas-d-ouvrier-neuf.md) (ancien amendement 58) : décision du mainteneur du 2026-12-11, par questionnaire : « Tout valider ».
- 2026-12-10 : amendement [`059-le-reveil-de-l-hote-sur-une-panique-la-panique-d-un-ouvrier`](amendements/059-le-reveil-de-l-hote-sur-une-panique-la-panique-d-un-ouvrier.md) (ancien amendement 59) : aucune validation écrite dans l'en-tête de l'ancien texte.
- 2026-12-11 : amendement [`060-l-interrupteur-des-systemes-tel-que-le-lot-l-ecrit`](amendements/060-l-interrupteur-des-systemes-tel-que-le-lot-l-ecrit.md) (ancien amendement 60) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après trois tours de la relecture complète, la conformité finale (tout versé à `6cda8313b`) et la lecture par lui des dernières retouches (DEC-243).
- 2026-12-11 : amendement [`061-un-fil-dedie-repose-sa-classe-depuis-son-corps`](amendements/061-un-fil-dedie-repose-sa-classe-depuis-son-corps.md) (ancien amendement 61) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après trois tours de la relecture complète, la conformité finale (tout versé à `9594f14b5`) et la lecture par lui des dernières retouches (DEC-243).
- 2026-12-11 : amendement [`062-le-demarrage-rend-la-main-apres-la-premiere-prise`](amendements/062-le-demarrage-rend-la-main-apres-la-premiere-prise.md) (ancien amendement 62) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après trois tours de la relecture complète et la conformité finale.
- 2026-12-11 : amendement [`063-un-essai-qui-attendait-un-fil-a-idle-la-classe-basse-tenue`](amendements/063-un-essai-qui-attendait-un-fil-a-idle-la-classe-basse-tenue.md) (ancien amendement 63) : décision du mainteneur du 2026-12-11, par questionnaire : « Tout valider ».
- 2026-12-11 : amendement [`064-un-plancher-pour-la-classe-des-ouvriers-de-service-sous`](amendements/064-un-plancher-pour-la-classe-des-ouvriers-de-service-sous.md) (ancien amendement 64) : validé par l'agent qui conduit le 2026-12-11 (DEC-233), après trois tours de la relecture complète et la conformité finale.
- 2026-12-11 : amendement [`065-un-refus-du-lanceur-dit-s-il-vient-d-un-arret`](amendements/065-un-refus-du-lanceur-dit-s-il-vient-d-un-arret.md) (ancien amendement 65) : validé par le mainteneur avec `commandes.md` [`005-commandes-la-porte-unique-et-l-enveloppe.md` §3.7.1](../007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md), dont il est la ligne jumelle, questionnaire du 2026-12-12 (DEC-315).
- 2026-12-12 : amendement [`066-le-jeu-d-un-lot-depuis-le-fil-d-un-essai-ecrit-une-fois`](amendements/066-le-jeu-d-un-lot-depuis-le-fil-d-un-essai-ecrit-une-fois.md) (ancien amendement 66) : à valider par le mainteneur (questionnaire).
- 2026-12-13 : amendement [`067-la-retenue-d-un-point-d-essai-attend-par-l-aide-commune-idle`](amendements/067-la-retenue-d-un-point-d-essai-attend-par-l-aide-commune-idle.md) (ancien amendement 67) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en cinq tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`068-les-choix-de-task-tenus-par-les-types-de-la-configuration`](amendements/068-les-choix-de-task-tenus-par-les-types-de-la-configuration.md) (ancien amendement 68) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en quatre tours, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-13 : amendement [`069-les-lectures-d-un-nud-et-d-une-voie-tenues-une-fois`](amendements/069-les-lectures-d-un-nud-et-d-une-voie-tenues-une-fois.md) (ancien amendement 69) : Validé par la session des doublons le 2026-12-13, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en six tours et relecture de conformité, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-14 : amendement [`070-un-travail-en-pas-indivisible-et-les-etats-d-un-travail`](amendements/070-un-travail-en-pas-indivisible-et-les-etats-d-un-travail.md) (ancien amendement 70) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après deux lectures de conformité et sa relecture des retouches de la seconde (`ab116635c`).
- 2026-12-14 : amendement [`071-une-etagere-reservee-aux-pas-indivisibles`](amendements/071-une-etagere-reservee-aux-pas-indivisibles.md) (ancien amendement 71) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après deux tours de relecture complète, sa relecture des corrections et deux lectures de conformité (`96611de07`).
- 2026-12-14 : amendement [`072-la-fenetre-de-preparation-et-les-fils-de-preparation`](amendements/072-la-fenetre-de-preparation-et-les-fils-de-preparation.md) (ancien amendement 72) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre lectures de conformité et sa relecture des reprises de la quatrième (`afe4c12bf`).
- 2026-12-14 : amendement [`073-la-sortie-rangee-par-bloc-tenue-seule-begin-exclusive`](amendements/073-la-sortie-rangee-par-bloc-tenue-seule-begin-exclusive.md) (ancien amendement 73) : validé par l'agent qui conduit le 2026-12-14 (DEC-233), après quatre tours de relecture complète, la conformité du lot et sa relecture des reprises (`937ca22a8`).
- 2026-12-15 : amendement [`074-preparation-rs-existe-deja-windowkind-ecrit-par-core-porte`](amendements/074-preparation-rs-existe-deja-windowkind-ecrit-par-core-porte.md) (ancien amendement 74) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après trois tours de relecture complète, la conformité du lot et ses corrections, relues par le conducteur.
- 2026-12-15 : amendement [`075-ce-qu-un-travail-en-etapes-se-lit-apres-l-arret`](amendements/075-ce-qu-un-travail-en-etapes-se-lit-apres-l-arret.md) (ancien amendement 75) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après deux tours de relecture complète du lot `travail-de-fond-etat-apres-arret` et la relecture par le conducteur de leurs retouches ; précise le amendement [`070-un-travail-en-pas-indivisible-et-les-etats-d-un-travail`](amendements/070-un-travail-en-pas-indivisible-et-les-etats-d-un-travail.md) points 2 et 3, le amendement [`024-la-relecture-de-l4-zone-b-voies-minuteurs-gardien-du-temps`](amendements/024-la-relecture-de-l4-zone-b-voies-minuteurs-gardien-du-temps.md) point 6 et le §3.12 point 12, aucune promesse retirée (DEC-264) : la pose refusée `task.stopping` et l'annulation fausse après l'arrêt tiennent.
- 2026-12-15 : amendement [`076-ce-que-le-code-de-taches-pret-de-preparation-precise-de-15`](amendements/076-ce-que-le-code-de-taches-pret-de-preparation-precise-de-15.md) (ancien amendement 76) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après trois tours de relecture complète, une conformité, la relecture de ses corrections et sa relecture des dernières (`9c3794a41`).
- 2026-12-15 : amendement [`077-les-fenetres-sans-allocation-seules-dans-leur-programme`](amendements/077-les-fenetres-sans-allocation-seules-dans-leur-programme.md) (ancien amendement 77) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après trois tours de relecture complète, ses corrections relues par le conducteur, et une lecture de conformité sans autre écart.
- 2026-12-15 : amendement [`078-le-canal-du-journal-de-l-ordonnanceur-nomme-une-fois`](amendements/078-le-canal-du-journal-de-l-ordonnanceur-nomme-une-fois.md) (ancien amendement 78) : Validé par la session des doublons le 2026-12-15, pendant l'absence du mainteneur (DEC-090, DEC-233) : relecture complète en un tour, conformité ; à confirmer par le mainteneur à son retour.
- 2026-12-16 : amendement [`079-les-commandes-task-nommees-par-leur-declaration`](amendements/079-les-commandes-task-nommees-par-leur-declaration.md) (ancien amendement 79) : validé par le mainteneur le 2026-12-16 (questionnaire).
- 2026-12-16 : amendement [`080-les-curs-de-la-machine-donnee-aux-essais-ecrits-une-fois`](amendements/080-les-curs-de-la-machine-donnee-aux-essais-ecrits-une-fois.md) (ancien amendement 80) : validé par le mainteneur le 2026-12-16 (questionnaire).
- 2026-12-15 : amendement [`081-aucun-travail-de-preparation-ne-depend-d-un-fil-plus-bas`](amendements/081-aucun-travail-de-preparation-ne-depend-d-un-fil-plus-bas.md) (ancien amendement 81) : validé par l'agent qui conduit le 2026-12-15 (DEC-233), après quatre tours de relecture complète, la dernière correction relue et écrite par le conducteur, et la lecture de conformité et ses retouches.
- 2026-12-16 : amendement [`082-l-etat-d-energie-qu-un-essai-donne-a-l-ordonnanceur-ecrit`](amendements/082-l-etat-d-energie-qu-un-essai-donne-a-l-ordonnanceur-ecrit.md) (ancien amendement 82) : validé par le mainteneur le 2026-12-16.
- 2026-12-17 : amendement [`083-le-graphe-d-un-essai-compile-et-les-traits-de-la-famille`](amendements/083-le-graphe-d-un-essai-compile-et-les-traits-de-la-famille.md) (ancien amendement 83) : à valider par le mainteneur.

## Amendements

Les anciens amendements de cette spec, un fichier par sujet, dans `amendements/` (DEC-365).

- [`001-les-dependances-propres-a-macos-et-le-mode-d-economie`](amendements/001-les-dependances-propres-a-macos-et-le-mode-d-economie.md)
- [`002-ce-que-le-lot-l0-a-trouve`](amendements/002-ce-que-le-lot-l0-a-trouve.md)
- [`003-ce-que-le-lot-l1-a-trouve`](amendements/003-ce-que-le-lot-l1-a-trouve.md)
- [`004-ce-que-la-conformite-de-l1-a-trouve`](amendements/004-ce-que-la-conformite-de-l1-a-trouve.md)
- [`005-ce-que-l-ecriture-de-l2-a-trouve`](amendements/005-ce-que-l-ecriture-de-l2-a-trouve.md)
- [`006-la-relecture-de-l2-premier-tour`](amendements/006-la-relecture-de-l2-premier-tour.md)
- [`007-la-relecture-de-l2-second-tour`](amendements/007-la-relecture-de-l2-second-tour.md)
- [`008-les-corrections-du-second-tour-de-l2`](amendements/008-les-corrections-du-second-tour-de-l2.md)
- [`009-le-protocole-de-recherche-et-de-sommeil-ecrit-une-fois`](amendements/009-le-protocole-de-recherche-et-de-sommeil-ecrit-une-fois.md)
- [`010-le-cinquieme-passage-de-conformite-de-l2`](amendements/010-le-cinquieme-passage-de-conformite-de-l2.md)
- [`011-le-septieme-passage-de-conformite-de-l2`](amendements/011-le-septieme-passage-de-conformite-de-l2.md)
- [`012-le-debut-de-l3-le-graphe`](amendements/012-le-debut-de-l3-le-graphe.md)
- [`013-l-ecriture-de-l3`](amendements/013-l-ecriture-de-l3.md)
- [`014-la-relecture-de-l3-premier-tour`](amendements/014-la-relecture-de-l3-premier-tour.md)
- [`015-les-corrections-du-premier-tour-de-l3`](amendements/015-les-corrections-du-premier-tour-de-l3.md)
- [`016-la-relecture-de-l3-second-tour`](amendements/016-la-relecture-de-l3-second-tour.md)
- [`017-les-corrections-du-second-tour-de-l3`](amendements/017-les-corrections-du-second-tour-de-l3.md)
- [`018-la-relecture-de-l3-troisieme-tour`](amendements/018-la-relecture-de-l3-troisieme-tour.md)
- [`019-la-relecture-des-essais-de-l3`](amendements/019-la-relecture-des-essais-de-l3.md)
- [`020-la-conformite-de-l3`](amendements/020-la-conformite-de-l3.md)
- [`021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2`](amendements/021-le-branchement-de-l4-voies-minuteurs-travaux-de-fond-sur-l2.md)
- [`022-l-ecriture-de-l4`](amendements/022-l-ecriture-de-l4.md)
- [`023-la-relecture-de-l4-zone-a-travaux-de-fond-et-branchement`](amendements/023-la-relecture-de-l4-zone-a-travaux-de-fond-et-branchement.md)
- [`024-la-relecture-de-l4-zone-b-voies-minuteurs-gardien-du-temps`](amendements/024-la-relecture-de-l4-zone-b-voies-minuteurs-gardien-du-temps.md)
- [`025-l-ecriture-de-l5`](amendements/025-l-ecriture-de-l5.md)
- [`026-l-audit-tout-est-reglable-du-code-fusionne`](amendements/026-l-audit-tout-est-reglable-du-code-fusionne.md)
- [`027-l-ecriture-de-la-facade-core-l7a`](amendements/027-l-ecriture-de-la-facade-core-l7a.md)
- [`028-les-arrets-de-l-auteur-de-core-l6-la-crate-des-modules`](amendements/028-les-arrets-de-l-auteur-de-core-l6-la-crate-des-modules.md)
- [`029-la-tache-d-amorcage-par-worker-demandee-par-la-carte`](amendements/029-la-tache-d-amorcage-par-worker-demandee-par-la-carte.md)
- [`030-le-contrat-des-modules-repris-l-ordonnanceur-note-le-nom`](amendements/030-le-contrat-des-modules-repris-l-ordonnanceur-note-le-nom.md)
- [`031-les-retouches-de-la-conformite-de-la-tache-d-amorcage`](amendements/031-les-retouches-de-la-conformite-de-la-tache-d-amorcage.md)
- [`032-la-conformite-du-lot-p1-tasks-ecarts-controle`](amendements/032-la-conformite-du-lot-p1-tasks-ecarts-controle.md)
- [`033-garder-de-quoi-revenir-la-ou-cela-coute-peu`](amendements/033-garder-de-quoi-revenir-la-ou-cela-coute-peu.md)
- [`034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot`](amendements/034-deux-blocages-du-code-fusionne-confirmes-hors-de-leur-lot.md)
- [`035-la-lecture-publique-du-fil-appelant-pour-l-image`](amendements/035-la-lecture-publique-du-fil-appelant-pour-l-image.md)
- [`036-l-arret-de-l-ordonnanceur-et-le-registre-des-commandes`](amendements/036-l-arret-de-l-ordonnanceur-et-le-registre-des-commandes.md)
- [`037-une-seule-origine-d-horloge-par-hote`](amendements/037-une-seule-origine-d-horloge-par-hote.md)
- [`038-le-gardien-du-temps-sur-un-fil-a-lui`](amendements/038-le-gardien-du-temps-sur-un-fil-a-lui.md)
- [`039-ce-que-le-code-de-core-l7b-a-rendu-public-dans-t3dd-tasks`](amendements/039-ce-que-le-code-de-core-l7b-a-rendu-public-dans-t3dd-tasks.md)
- [`040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology`](amendements/040-l-audit-du-code-de-t3dd-tasks-et-de-t3dd-topology.md)
- [`041-la-machine-d-une-rangee-donnee-aux-essais-qui-ne-portent`](amendements/041-la-machine-d-une-rangee-donnee-aux-essais-qui-ne-portent.md)
- [`042-les-commandes-declarees-interactive-ont-leur-ouvrier`](amendements/042-les-commandes-declarees-interactive-ont-leur-ouvrier.md)
- [`043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs`](amendements/043-mesurer-d-abord-la-reserve-de-taches-le-vol-et-les-bancs.md)
- [`044-un-fil-de-service-endormi-decrit-une-fois`](amendements/044-un-fil-de-service-endormi-decrit-une-fois.md)
- [`045-les-aides-d-essai-de-l-ordonnanceur-telles-que-le-lot-11`](amendements/045-les-aides-d-essai-de-l-ordonnanceur-telles-que-le-lot-11.md)
- [`046-l-ouvrier-de-l-attente-tel-que-le-lot-15-l-ecrit`](amendements/046-l-ouvrier-de-l-attente-tel-que-le-lot-15-l-ecrit.md)
- [`047-les-essais-de-l-ouvrier-de-l-attente-les-ouvriers-de-service`](amendements/047-les-essais-de-l-ouvrier-de-l-attente-les-ouvriers-de-service.md)
- [`048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent`](amendements/048-une-voie-et-un-retrait-de-graphe-qui-paniquent-rendent.md)
- [`049-le-role-main-prend-une-classe-posee`](amendements/049-le-role-main-prend-une-classe-posee.md)
- [`050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts`](amendements/050-un-systeme-s-eteint-et-se-rallume-ses-executions-ses-sauts.md)
- [`051-le-travail-du-moteur-qu-une-personne-attend-va-a-l-ouvrier`](amendements/051-le-travail-du-moteur-qu-une-personne-attend-va-a-l-ouvrier.md)
- [`052-le-pret-de-priorite-de-l-arret-et-l-aide-de-qui-attend`](amendements/052-le-pret-de-priorite-de-l-arret-et-l-aide-de-qui-attend.md)
- [`053-un-ouvrier-fait-ce-qu-il-garde-avant-de-poser-sa-classe`](amendements/053-un-ouvrier-fait-ce-qu-il-garde-avant-de-poser-sa-classe.md)
- [`054-un-fil-lit-sa-classe-avant-de-la-changer-pour-la-premiere`](amendements/054-un-fil-lit-sa-classe-avant-de-la-changer-pour-la-premiere.md)
- [`055-une-montee-de-classe-refusee-le-fil-reste-ou-il-est-et-c`](amendements/055-une-montee-de-classe-refusee-le-fil-reste-ou-il-est-et-c.md)
- [`056-les-preparations-du-lancement-sont-du-travail-attendu`](amendements/056-les-preparations-du-lancement-sont-du-travail-attendu.md)
- [`057-un-fil-dedie-qui-travaille-pour-une-personne-qui-attend`](amendements/057-un-fil-dedie-qui-travaille-pour-une-personne-qui-attend.md)
- [`058-un-refus-des-classes-d-une-application-pas-d-ouvrier-neuf`](amendements/058-un-refus-des-classes-d-une-application-pas-d-ouvrier-neuf.md)
- [`059-le-reveil-de-l-hote-sur-une-panique-la-panique-d-un-ouvrier`](amendements/059-le-reveil-de-l-hote-sur-une-panique-la-panique-d-un-ouvrier.md)
- [`060-l-interrupteur-des-systemes-tel-que-le-lot-l-ecrit`](amendements/060-l-interrupteur-des-systemes-tel-que-le-lot-l-ecrit.md)
- [`061-un-fil-dedie-repose-sa-classe-depuis-son-corps`](amendements/061-un-fil-dedie-repose-sa-classe-depuis-son-corps.md)
- [`062-le-demarrage-rend-la-main-apres-la-premiere-prise`](amendements/062-le-demarrage-rend-la-main-apres-la-premiere-prise.md)
- [`063-un-essai-qui-attendait-un-fil-a-idle-la-classe-basse-tenue`](amendements/063-un-essai-qui-attendait-un-fil-a-idle-la-classe-basse-tenue.md)
- [`064-un-plancher-pour-la-classe-des-ouvriers-de-service-sous`](amendements/064-un-plancher-pour-la-classe-des-ouvriers-de-service-sous.md)
- [`065-un-refus-du-lanceur-dit-s-il-vient-d-un-arret`](amendements/065-un-refus-du-lanceur-dit-s-il-vient-d-un-arret.md)
- [`066-le-jeu-d-un-lot-depuis-le-fil-d-un-essai-ecrit-une-fois`](amendements/066-le-jeu-d-un-lot-depuis-le-fil-d-un-essai-ecrit-une-fois.md)
- [`067-la-retenue-d-un-point-d-essai-attend-par-l-aide-commune-idle`](amendements/067-la-retenue-d-un-point-d-essai-attend-par-l-aide-commune-idle.md)
- [`068-les-choix-de-task-tenus-par-les-types-de-la-configuration`](amendements/068-les-choix-de-task-tenus-par-les-types-de-la-configuration.md)
- [`069-les-lectures-d-un-nud-et-d-une-voie-tenues-une-fois`](amendements/069-les-lectures-d-un-nud-et-d-une-voie-tenues-une-fois.md)
- [`070-un-travail-en-pas-indivisible-et-les-etats-d-un-travail`](amendements/070-un-travail-en-pas-indivisible-et-les-etats-d-un-travail.md)
- [`071-une-etagere-reservee-aux-pas-indivisibles`](amendements/071-une-etagere-reservee-aux-pas-indivisibles.md)
- [`072-la-fenetre-de-preparation-et-les-fils-de-preparation`](amendements/072-la-fenetre-de-preparation-et-les-fils-de-preparation.md)
- [`073-la-sortie-rangee-par-bloc-tenue-seule-begin-exclusive`](amendements/073-la-sortie-rangee-par-bloc-tenue-seule-begin-exclusive.md)
- [`074-preparation-rs-existe-deja-windowkind-ecrit-par-core-porte`](amendements/074-preparation-rs-existe-deja-windowkind-ecrit-par-core-porte.md)
- [`075-ce-qu-un-travail-en-etapes-se-lit-apres-l-arret`](amendements/075-ce-qu-un-travail-en-etapes-se-lit-apres-l-arret.md)
- [`076-ce-que-le-code-de-taches-pret-de-preparation-precise-de-15`](amendements/076-ce-que-le-code-de-taches-pret-de-preparation-precise-de-15.md)
- [`077-les-fenetres-sans-allocation-seules-dans-leur-programme`](amendements/077-les-fenetres-sans-allocation-seules-dans-leur-programme.md)
- [`078-le-canal-du-journal-de-l-ordonnanceur-nomme-une-fois`](amendements/078-le-canal-du-journal-de-l-ordonnanceur-nomme-une-fois.md)
- [`079-les-commandes-task-nommees-par-leur-declaration`](amendements/079-les-commandes-task-nommees-par-leur-declaration.md)
- [`080-les-curs-de-la-machine-donnee-aux-essais-ecrits-une-fois`](amendements/080-les-curs-de-la-machine-donnee-aux-essais-ecrits-une-fois.md)
- [`081-aucun-travail-de-preparation-ne-depend-d-un-fil-plus-bas`](amendements/081-aucun-travail-de-preparation-ne-depend-d-un-fil-plus-bas.md)
- [`082-l-etat-d-energie-qu-un-essai-donne-a-l-ordonnanceur-ecrit`](amendements/082-l-etat-d-energie-qu-un-essai-donne-a-l-ordonnanceur-ecrit.md)
- [`083-le-graphe-d-un-essai-compile-et-les-traits-de-la-famille`](amendements/083-le-graphe-d-un-essai-compile-et-les-traits-de-la-famille.md)

## Choix du mainteneur

- Sous Windows, les fils de service et les fils qu'une personne attend ont la priorité normale par défaut. Ce réglage reste modifiable (DEC-370).
