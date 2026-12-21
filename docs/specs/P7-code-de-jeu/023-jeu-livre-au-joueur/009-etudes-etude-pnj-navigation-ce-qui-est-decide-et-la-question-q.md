# Étude R&D : personnages non joueurs, navigation et foules — partie 1/3
Index : [etude-pnj-navigation.md](008-etudes-etude-pnj-navigation.md)

## 1. Ce qui est décidé, et la question que l'étude tranche

**Décidé.** Le moteur vise 120 images par seconde et le monde d'un nouveau jeu avance **120 fois
par seconde** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`, DEC-116). La machine du mainteneur n'est pas une
référence (DEC-148) ; aucune fonction n'est absente, un chemin qui manque de matériel est écrit
et bloqué, visible (DEC-142). Tout est multijoueur par défaut, avec un serveur qui fait foi
(DEC-136). Toute action en jeu est une commande, ce qui permet à une IA de tester le jeu
(DEC-132). Les modules sont au choix du projet (DEC-101). Les licences sont permissives
seulement (DEC-061 ; `deny.toml` admet MIT, Apache-2.0, BSD-2/3, ISC, Zlib, BSL-1.0, CC0,
Unicode). Un modèle d'IA local est prévu pour l'éditeur, pas pour le jeu (DEC-135, P8).

**Ce qui manque.** Aucun chantier ne porte les personnages non joueurs (PNJ) : O-3 est restée
ouverte (« Choix du mainteneur » des specs, R-17). Trillion3D n'a **rien** : ni maillage de navigation,
ni chemin, ni évitement, ni foule, ni comportement `[source : docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/001-trillion3d-sequenceur-et-navigation.md, partie B]`.
Il n'y a donc rien à reprendre, et aucun nom à éviter venu de lui.

**La question.** Quelle est la meilleure combinaison connue pour des mondes très peuplés et
crédibles à 120 images par seconde, et dans quel chantier la placer ? Réponse courte : un
**chantier dédié P6, après P6 et avant P7** (section 9), bâti sur une idée simple : *le
nombre de PNJ ne coûte jamais plus que le budget qu'on lui donne*, grâce à des niveaux de détail
de l'IA décidés par un budget et non par une distance (section 3.7).

## 2. Le cadre chiffré : ce que 120 images par seconde laisse à l'IA

- 1 s / 120 = **8,33 ms** pour tout le pas, rendu, physique, animation et IA compris
  `[inférence : arithmétique]`.
- Une règle ancienne dit que l'IA ne doit pas dépasser environ **10 %** du temps d'image dans
  les jeux du commerce `[source : mémoire de master de l'Université de Western Ontario, trouvée par
  recherche, résumé seul ; non vérifié sur le texte]`. À 120 Hz, cela fait **moins d'1 ms** de
  temps de calcul par pas, réparti sur les cœurs `[inférence]`. C'est ce que j'appelle « budget
  IA » plus bas ; ce n'est pas une mesure, c'est une cible à fixer par banc.
- Conséquence : **personne ne décide à 120 Hz**. Les jeux livrés étalent le travail dans le
  temps (voir 3.7). La simulation à 120 Hz de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` reste le cadre pour le mouvement et la
  physique ; la décision tourne à 5-20 Hz, étalée `[inférence, cohérente avec « un système peut
  demander d'être rappelé après un délai », frame.md, introduction]`.

### Ce que nos specs et designs prévoient aujourd'hui

| Sujet | Où | Ce qui est prévu | Écart pour les PNJ |
|-------|----|------------------|--------------------|
| Pas fixe 120 Hz, rattrapage borné, rappel après délai | `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.3-3.6, §3.14 | oui | un système PNJ à cadence propre doit s'y inscrire ; rien de dit sur un budget IA |
| Travail étalé, priorités, workers sur tous les cœurs | `ordonnanceur.md` §3.6 | quatre bandes de priorité, aucun verrou | pas de « travail à budget » qui s'arrête de lui-même à une durée |
| Positions `f64`, copies `f32` « pour le rendu, l'audio, la navigation » | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` EX-24 ; `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` EX-24, Q-13 | oui (spec) | la navigation n'a pas de design ; la règle « sommets locaux à la tuile » est dans la spec seulement |
| Hiérarchie : une foule attachée paie le pire prix | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.12 (10 000 personnages × 20 entités = 200 000 nœuds) | la table en ordre de parcours | un PNJ ne doit pas porter 20 entités attachées ; à écrire dans le design de P6 |
| Photo du monde, retour en arrière, `predicted` | `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` §3.17, `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.15, DEC-136 | oui, option `rollback` | l'état IA doit tenir dans la photo : colonnes compactes |
| Foule animée sur GPU, continuité avec le chemin « héros » | `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md` EX-19, Q-10, ANI-F12 ; P6 banc `animation-foule` | à concevoir en P6 | le lien décision → animation n'est pas défini |
| Mouvement de personnage synchrone, coût sériel | `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` PHY-F8 ; contrôleur de personnage de Jolt prévu en P5 | oui | un PNJ conduit par la physique coûte trop cher pour une foule : il faut un chemin sans physique |
| Navigation, IA | `core-modele-objet.md` : la lecture du module de foule de l'ECS de l'app de référence n'a pas lu ses modules de mouvement ni de navigation | rien | aucune spec de l'app de référence sur la navigation : l'étude est la seule base |

