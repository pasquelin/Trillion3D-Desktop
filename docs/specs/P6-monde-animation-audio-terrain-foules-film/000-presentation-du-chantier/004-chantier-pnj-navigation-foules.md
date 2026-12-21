# P6d — Personnages non joueurs, navigation et foules

| | |
|---|---|
| **But** | Des PNJ qui décident, perçoivent, se déplacent et s'évitent, du héros unique à la foule, sous un budget de temps d'IA par pas qui ne ralentit jamais la frame. |
| **Spec d'entrée** | aucune spec de l'app de référence ; la référence est l'étude `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` (Trillion3D n'a aucune navigation à étudier) |
| **Études d'entrée** | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` (DEC-170, DEC-171, DEC-172) ; à connaître : `etude-p1-ecs.md`, `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` |
| **Designs à produire** | `docs/specs/P6-monde-animation-audio-terrain-foules-film/373-pnj-navigation-et-foules/005-navigation-maillage-tuiles-chemins-et-liens.md`, `foules-et-detail-ia.md`, `decision-et-perception.md`, `pnj-langage.md` |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P6b validé ; s'appuie sur P1 (ECS, ordonnanceur, frame, commandes, réglages), P5 (requêtes de scène, contrôleur), P6 (cellules, `f64`), P6c (terrain), P6b (animation, audio) ; P9 pour la réplication |

P6e suit P6d, et P7 dépend de P6e : l'ordre est P6b, P6d, P6e, P7. Ce chantier tranche la question O-3 (DEC-170).

## Études d'entrée obligatoires (DEC-150)

Ces études sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (T-IA-1 à T-IA-10, T-NON-13), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` | budget de temps d'IA par pas et marché de niveaux de détail (DEC-171) ; décision étalée à 5-20 Hz ; navigation en tuiles du monde ; évitement ORCA à nous ; perception en lots ; l'IA comme système d'autorité (DEC-136) ; PNJ à modèle de langage en module facultatif ; brevets relevés à relire avant le design (DEC-172) |
| `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` | perception par lots de rayons, contrôleur léger groupable pour les foules, déterminisme de la foule (T-PHY-10, T-PHY-11) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md` | quatre niveaux d'animation liés à T-IA-1, phase par graine, foule évaluée sur GPU (T-ANI-3, T-ANI-12) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | graphe de zones partagé avec l'audio, événements de bruit, délai de réaction (T-AUD-8, T-AUD-14) |
| `etude-monde-ouvert.md` | graphe de routes par cellule, quatre niveaux de circulation, population semée (T-MON-14) |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` | les points d'accroche de l'IA vers le code de jeu : objets intelligents appuyés sur l'inventaire et les capacités, dialogues comme source de répliques, dialogue à modèle de langage hors chemin livré (T-JEU-20, T-JEU-21, T-JEU-24, T-NON-48 ; DEC-205, DEC-206) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-etudes-etude-export-web.md` | les deux chemins : un plafond de PNJ et d'évitement lié aux budgets de l'export, qui ne limitent jamais le natif (T-WEB-6, T-WEB-19 ; DEC-215) |

## Pourquoi ce chantier

Question O-3 tranchée par DEC-170 : l'IA a besoin de l'animation et du son (P6b), des cellules
du monde et du terrain (P6, P6c) et des requêtes de la physique (P5) ; le code de jeu (P7)
doit déjà offrir ses points d'accroche. Quatre designs partagent un budget et des données :
les disperser recréerait le défaut « plusieurs systèmes aux budgets incomparables ».

## Designs et crates

| Design | Contenu | Crate |
|--------|---------|-------|
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/373-pnj-navigation-et-foules/005-navigation-maillage-tuiles-chemins-et-liens.md` | Maillage de navigation en tuiles du monde (cellules de P6, tuiles locales en `f32`, clé de contenu, génération de fond, cuisson avec le monde), chemins hiérarchiques et asynchrones, liens à état (portes, ascenseurs, sauts, grimpes) comme drapeaux de coût ; `rerecast` et `polyanya` mesurés d'abord, les nôtres s'ils perdent | `t3dd_nav` (provisoire, DEC-015) |
| `foules-et-detail-ia.md` | Les quatre niveaux de détail d'IA, le budget de temps d'IA par pas (DEC-171), l'évitement ORCA à nous à trois niveaux avec chemin GPU écrit, la simulation à distance, le continuum d'animation héros vers foule | `t3dd_crowd` (provisoire) |
| `decision-et-perception.md` | Pile de décision à trois étages (emplois du temps, arbre plat avec utilité, planificateur hiérarchique), en données Rust sans script ; perception en lots à budget, ouïe par événements, mémoire, délai de réaction réglable ; outils de débogage (trace, défilement par la photo, superpositions) | `t3dd_ai` (provisoire) |
| `pnj-langage.md` | Interface des PNJ à modèle de langage : module facultatif éteint par défaut ; l'IA classique décide, le modèle propose, le résultat est enregistré. **L'interface est conçue ici ; le code vient après P8c**, sur son infrastructure de modèles | `t3dd_npc_language` (provisoire) |

## Budget de temps d'IA par pas (DEC-171)

Le nombre de PNJ n'a pas de cible fixe. Un budget de temps d'IA par pas, réglable (de l'ordre
d'une milliseconde, fixé par le banc `bench/foule-120`), gouverne : au-delà, les PNJ passent à
un niveau de détail d'IA plus simple et le pas ne ralentit jamais. Le temps d'IA est mesuré et
visible. Le nombre de PNJ monte avec la machine (DEC-141, DEC-148).

## Brevets (DEC-172)

Un conseil en brevets relit les brevets relevés par l'étude (Disney US 10,702,778, AMD
US 8,810,590, Bitpart AI US 12,403,402) **avant le design** ; la recherche de brevets reste à
finir sur les champs de flux, l'évitement, l'IA à niveaux de détail et les PNJ à modèle de
langage. D'ici là : l'état d'un lien est un drapeau de coût, jamais une regénération de tuile ;
pas de pipeline « transcription vers réseau de tâches puis directeur » ; le chemin GPU de foule
est écrit mais son déclenchement attend la relecture (T-NON-13).

## Multijoueur par défaut (DEC-136)

L'IA des PNJ est un système d'autorité : graine par entité, état compact dans la photo du
monde, PNJ proches répliqués un par un, foule ambiante répliquée par graine, pertinence sur
l'index de cases. Déterminisme « même binaire, même machine » par défaut, bit à bit partout
seulement à la demande du projet (DEC-172).

## Dans l'éditeur (DEC-063)

Panneaux et superpositions d'IA : maillage, chemins, cônes de vue, niveaux de détail ; test par
scénarios. Chaque action du panneau est une commande (règle n°3).

## Défauts visés

| Défaut | Ce que P6d doit montrer |
|--------|-------------------------|
| D2 | La décision, la perception et l'évitement tournent en parallèle sur les workers. |
| D4 | Zéro allocation par PNJ dans un pas, prouvée par test. |
| D15 | Le temps d'IA ne retarde jamais le pas : rétrograder plutôt que ralentir. |
| D16 | PNJ hors champ, immobile ou lointain : coût quasi nul ; une tuile n'est régénérée que si son contenu change. |

## Techniques

| MUST dans la première version | SHOULD |
|-------------------------------|--------|
| T-IA-1, T-IA-2, T-IA-4, T-IA-8 | T-IA-3, T-IA-5, T-IA-6, T-IA-7, T-IA-10 ; T-IA-9 (NICE) |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Nombre de PNJ par niveau sous le budget | `bench/foule-120` | temps par pas et 99e centile, avec et sans marché de budget |
| Navigation | `bench/nav-generation`, `bench/nav-chemins`, `bench/nav-mise-a-jour` | `rerecast`, `polyanya` et les nôtres |
| Évitement | `bench/evitement` | ORCA SIMD, `dodgy_2d`, RVO2, version GPU |
| Perception | `bench/perception` | rayons en lot contre rayons un à un |
| Photo du monde | `bench/pnj-photo` | 10 000 et 100 000 PNJ |
| Décision | `bench/pnj-decision` | zéro allocation prouvée |
| Modèle de langage | `bench/pnj-langage` | après P8c |
| C-1, C-2, C-5, C-6, C-8, C-9 | — | toujours mesurés |

Aucun chiffre de l'étude n'est une mesure faite chez nous. Exemple : `examples/p6d-foule`, une
ville peuplée de PNJ qui marchent, s'évitent et réagissent, pilotée par commandes.

## Surface de commande minimale

- PNJ : lister, créer, fixer un but, lire le niveau de détail d'IA et le temps d'IA ;
- navigation : lire l'état des tuiles, forcer une régénération, trouver un chemin, lire un lien ;
- foule : lire le budget et son usage, régler le budget, choisir le niveau d'un groupe ;
- perception : lire ce qu'un PNJ perçoit, injecter un bruit ;
- décision : lire la trace d'une décision, rejouer une trace.

## Déroulé

1. Faire relire les brevets relevés par un conseil ; relire l'étude.
2. Rédiger les quatre designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots (sauf `pnj-langage`, après P8c), mesurer.
4. `docs/specs/000-suivi/RAPPORT-P6d.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les quatre designs portent `Statut : VALIDÉ`.
- [ ] Le budget de temps d'IA tient sous charge : le pas ne ralentit jamais.
- [ ] Navigation, évitement, décision et perception tournent et se pilotent par commandes.
- [ ] Les points d'accroche de l'IA sont prêts pour P7.
- [ ] Le rapport est déposé.
