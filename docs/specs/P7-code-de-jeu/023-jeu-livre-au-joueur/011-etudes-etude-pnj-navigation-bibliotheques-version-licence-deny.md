# Étude R&D : personnages non joueurs, navigation et foules — partie 3/3
Index : [etude-pnj-navigation.md](008-etudes-etude-pnj-navigation.md)

## 5. Bibliothèques : version, licence, `deny.toml`

Toutes les lignes viennent de l'interface de crates.io lue le 2026-11-18, sauf mention.

| Brique | Nom | Version | Licence | Admise ? | Mis à jour | Remarque |
|--------|-----|---------|---------|----------|------------|----------|
| Génération de maillage | `rerecast` | 1.0.0 | MIT OU Apache-2.0 | oui | 2026-11-15 | port de Recast ; base de banc |
| Pont vers moteur | `bevy_rerecast` (non lu) | n.d. | n.d. | n.d. | n.d. | lié à un autre moteur : écarté |
| Génération | `oxidized_navigation` | 0.12.0 | MIT OU Apache-2.0 | oui | 2024-12-25 | lié à un autre moteur ; ancien |
| Chemins sur maillage | `polyanya` | 0.18.0 | MIT OU Apache-2.0 | oui | 2026-10-27 | angles libres |
| Navigation d'agents | `landmass` | 0.9.3 | MIT OU Apache-2.0 | oui | 2026-10-11 | chemins, lissage, direction, évitement (dit le README) |
| Évitement 2D | `dodgy_2d` | 0.5.5 | MIT OU Apache-2.0 | oui | 2025-04-24 | ORCA 2D ; une version 3D existe `[non vérifié]` |
| Évitement de référence | RVO2 (C++98) | n.d. | Apache-2.0 | oui, mais C++ | n.d. | comparateur seulement |
| Génération de référence | Recast/Detour (C++) | n.d. | Zlib | oui, mais C++ | n.d. | comparateur seulement |
| Arbres | `bonsai-bt` | 0.14.0 | MIT | oui | 2026-09-22 | comparateur ; nous écrivons le nôtre |
| Utilité | `big-brain` | 0.22.0 | Apache-2.0 | oui | 2024-11-30 | lié à un autre moteur ; ancien |
| GOAP | `dogoap` | 0.5.0 | non lue | à lire | 2025-05-21 | peu utilisée (7 031 téléchargements) |
| Inférence LLM | `candle-core` | 0.11.1 | MIT OU Apache-2.0 | oui | 2026-10-31 | 12 millions de téléchargements |
| Inférence LLM | `mistralrs` | 0.8.1 | MIT | oui | 2026-04-02 | |
| Virgule fixe | `fixed` | 1.31.0 | MIT OU Apache-2.0 | oui | 2026-03-20 | seulement si un jeu veut le déterminisme bit-à-bit |

**Constats.** Toutes les crates de navigation ouvertes ont **peu de mainteneurs** (un à trois) et
sont écrites pour un moteur précis ; aucune ne gère nos `f64`, notre ECS en colonnes, ni les
niveaux d'IA `[inférence]`. Je n'ai pas vérifié si elles contiennent du code `unsafe` ni leur
graphe de dépendances ; `cargo deny` le dira au design `[non vérifié]`. Aucune bibliothèque
sous GPL, LGPL ou MPL n'a été retenue.

## 6. Par plateforme

Rien n'est supposé (DEC-148). Table « capacité, chemin, repli » (DEC-142) :

| Capacité | Chemin principal | Repli écrit | Plateformes concernées |
|----------|------------------|-------------|------------------------|
| Décisions, arbres, utilité | processeur, tâches sur tous les cœurs lus au démarrage | une seule file si un cœur | toutes |
| Génération de tuiles | travailleurs de fond, un par cœur libre | tuile par tuile, plus lent ; la tuile se publie quand elle est prête | toutes |
| Évitement de foule, grand nombre | **calcul GPU** si la machine en offre (D3D12, Vulkan, Metal supposent des shaders de calcul) `[inférence ; WebGPU aussi, non vérifié ici]` | version SIMD multicœur ; au-delà du budget, niveau d'IA plus bas | PC, consoles, mobiles puissants |
| GPU absent ou occupé | : | le même solveur sur processeur ; la foule monte moins haut, mais jamais en erreur | mobiles modestes, web |
| Plusieurs GPU | un GPU peut porter le calcul de foule pendant que l'autre dessine `[inférence]` | un seul GPU : partage de temps | PC haut de gamme |
| Mémoire séparée ou unifiée | pas de supposition : les buffers de foule se déclarent par la couche GPU | copie explicite si séparée | PC contre Apple |
| Modèle de langage local | module `pnj-langage`, GPU ou processeur selon la mémoire lue (PUBG Ally : 8 Go au total) | modèle plus petit, ou source de répliques écrites ; **jamais** un jeu qui casse | PC ; consoles et mobiles : à mesurer ; web : bloqué, visible |
| Déterminisme bit-à-bit | option du projet (`math.deterministic`) | « même binaire, même machine » par défaut | toutes |
| Export web | maillage cuit à l'avance, évitement CPU, foule plafonnée | décisions allégées | web (le jeu exporté ne reçoit que ce que l'export sait porter ; plafond propre à l'export, DEC-060) |

**Mobile** : les champs de flux consomment de la mémoire par but (Pentheny, GAP 1 ch. 24) ;
préférer la carte de voies et les emplois du temps. **Consoles** : leurs interfaces sont sous
accord de confidentialité ; rien de propre à une console n'est supposé ici. **Aucune plateforme
n'est mesurée** par cette étude.

## 7. La combinaison recommandée, et ce qui reste un pari

**Combinaison.**
1. Un **monde de PNJ en colonnes** (position, vitesse, but, niveau d'IA, état, graine) plutôt que
   des entités lourdes ; hiérarchie à l'état d'exception.
2. **Quatre niveaux d'IA décidés par un budget** (LOD Trader), non par la distance ; rétrogradation
   plutôt que ralentissement.
3. **Décision à 5-20 Hz étalée** au-dessus d'un mouvement à 120 Hz ; le rendu interpole (le pas
   fixe et l'interpolation de `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` s'en chargent).
4. **Navigation en tuiles** du monde, générée et mise à jour au niveau de la tuile, chemins
   hiérarchiques, champs de flux pour les groupes, liens à état pour portes, ascenseurs et sauts.
5. **Évitement ORCA à nous**, trois niveaux, avec chemin GPU écrit et choisi par banc.
6. **Perception en lots à budget**, partageant le graphe de zones avec l'audio.
7. **Modèle de langage en module facultatif**, autorité seule, résultat enregistré.
8. **Débogage** par photo du monde, trace de décision et banc de scénarios en CI.

**Pourquoi cela bat ce qui existe** `[inférence]` : les jeux cités font ces choses *séparément*,
avec des réglages à la main (seuils de distance, recyclage d'acteurs) ; ici le budget est la
règle, la photo du monde donne le défilement et le rejeu, et les niveaux sont des données. Le
moteur de comparaison fournit une ECS de foule et un maillage en tuiles, mais ses pages ne
montrent ni budget d'IA, ni niveau d'IA décidé par budget, ni garantie à 120 Hz `[source : pages
de documentation lues, qui ne le mentionnent pas ; absence n'est pas preuve]`.

**Paris à mesurer avant de choisir.** (a) Maillage `rerecast` contre Recast C++ en vitesse de
tuile et en résultat ; (b) évitement CPU SIMD contre GPU, point de croisement ; (c) champs de
flux contre chemins partagés, en mémoire et en temps ; (d) combien de PNJ de niveau 0 tiennent
dans 1 ms ; (e) le coût de la photo du monde avec 100 000 PNJ ; (f) petit modèle local : temps
de réponse et part de mémoire vidéo prise au rendu.

## 8. Ce que les designs déjà écrits doivent prévoir dès maintenant

Aucune réécriture ; des *amendements de place* (les designs de P1 ne sont pas encore validés).

| Design | Section | À prévoir |
|--------|---------|-----------|
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | §3.12 (hiérarchie) | écrire noir sur blanc : « un PNJ de foule n'a pas d'entités attachées » ; prévoir des colonnes à largeur fixe par famille d'IA |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | §3.17 (photo, retour en arrière) | compter la photo d'un grand nombre de PNJ ; marquer ce qui n'est *pas* prédit (niveaux 2-3) |
| `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` | EX-24 | dire que la copie `f32` de navigation est *locale à la tuile*, pas globale |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | §3.4-3.6 | une **famille de systèmes à cadence propre et à budget** (décision, perception, chemins) qui s'arrête à un temps donné, rappelée au pas suivant |
| `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` | §3.15 | l'IA des PNJ est un système d'**autorité** (écrit l'état), pas un émetteur de commandes ; les ordres, eux, sont des commandes |
| `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` | §3.6 | une bande de priorité pour le travail de fond « tuiles et chemins », annulable ; requêtes asynchrones qui rendent un résultat à un pas suivant |
| `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | placement spatial | un **index de cases** commun (perception, évitement, pertinence réseau) plutôt que trois |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` / `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md` | familles | les familles `pnj.*`, `nav.*`, `foule.*` (défauts de budget, cadences, niveaux) et leurs commandes de diagnostic |
| `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` | modules par défaut (DEC-101, DEC-147) | modules `nav`, `pnj`, `foule`, `pnj-langage`, **tous au choix** ; nouveau projet : `nav` et `pnj` actifs, `pnj-langage` éteint |

## 9. Où placer le chantier, et ce qu'il demande avant lui

**Recommandation : un chantier nouveau, P6 « Personnages non joueurs, navigation et foules »,
placé après P6 (animation, audio, interface) et avant P7 (code de jeu).**

Pourquoi là, et pas ailleurs `[inférence]` :
- **Avant P7.** Le code de jeu en Rust (P7) est l'endroit où l'auteur écrit ses comportements ;
  l'interface de P7 doit déjà offrir les points d'accroche IA (intentions, ordres, source de
  répliques). Placer l'IA après P7 obligerait à rouvrir cette interface.
- **Après P6.** L'IA a besoin de l'animation (mouvement apparié, sauts à cible, foule GPU, 3.8)
  et de l'audio (perception de l'ouïe). Sans elles, on ne mesurerait pas le coût réel d'un PNJ,
  seulement celui de sa décision.
- **Après P6 et P6.** Les tuiles de navigation suivent les cellules du monde et la géométrie
  du terrain ; l'origine flottante et le streaming sont ceux de P6.
- **Après P5.** Perception (rayons), contrôleur de personnage et liens physiques.
- **Pas après P10.** L'IA conditionne le *contenu* d'un jeu peuplé ; la remettre tout à la fin
  retarde les premiers jeux crédibles. P10 (rendu avancé) ne la touche pas.
- **Pas dispersé dans les chantiers existants.** Quatre designs (navigation, foules, décision,
  perception) partagent un budget et des données ; les disperser recrée le défaut « plusieurs
  systèmes aux budgets incomparables ».

**Contenu proposé** (quatre designs, comme P6 en a deux) : `docs/specs/P6-monde-animation-audio-terrain-foules-film/373-pnj-navigation-et-foules/005-navigation-maillage-tuiles-chemins-et-liens.md` (maillage, tuiles,
chemins, liens), `foules-et-detail-ia.md` (niveaux, budget, évitement, simulation à distance),
`decision-et-perception.md` (arbres, utilité, HTN, perception, mémoire, débogage), et l'interface
`pnj-langage.md` écrite mais mise en œuvre après P8. Dépend de P1 (ECS, ordonnanceur, frame,
commandes, réglages), P5 (requêtes de scène, contrôleur), P6 (cellules, `f64`), P6 (terrain),
P6 (animation, audio) ; s'appuie en plus sur P9 pour la réplication (la décision est autoritaire,
le transport est de P9).

**Ce qu'il demande des chantiers avant lui** : voir section 8 pour P1 ; P5 doit offrir des
requêtes de scène **en lots** (pas un appel par rayon) et un contrôleur de personnage *léger*
(sans coût de balayage répété, PHY-F8) ; P6 doit exposer les cellules actives et leurs
événements ; P6, la géométrie de marche ; P6, l'interface d'intentions (3.8) et un continuum
d'animation héros → foule (Q-10).

## 10. Les dix recommandations

1. **Créer P6** (après P6, avant P7) et trancher O-3 ainsi (section 9).
2. **Budget IA décidé par un marché de niveaux** (quatre niveaux), jamais par la seule distance ;
   rétrograder plutôt que ralentir le pas.
3. **Décision étalée à 5-20 Hz** au-dessus d'un mouvement à 120 Hz ; un plafond de temps IA par
   pas, mesuré et visible.
4. **Pile de décision à trois étages** : emplois du temps (foule), arbre plat + utilité
   (proches), HTN (héros) ; tous en données Rust, aucun script.
5. **Navigation en tuiles du monde** : `rerecast` mesuré d'abord contre Recast C++, tuiles locales
   `f32`, clé de contenu, génération de fond, chemins hiérarchiques et asynchrones.
6. **Évitement ORCA à nous**, 3 niveaux, formes en capsule ou rectangle, chemin GPU écrit et
   choisi par banc ; `dodgy_2d` et RVO2 comme comparateurs.
7. **Liens à état** pour portes, ascenseurs, sauts et grimpes ; un état = un drapeau de coût,
   pas une regénération.
8. **Perception en lots à budget**, ouïe par événements et graphe de zones partagé avec l'audio,
   délai de réaction réglable (défaut 0,3 s).
9. **L'IA est un système d'autorité** (DEC-136) : graine par entité, état compact dans la photo,
   foule ambiante répliquée par graine ; trace de décision et défilement par la photo.
10. **Modèle de langage en module facultatif** : l'IA classique décide, le modèle propose, résultat
    enregistré ; interface en P6, mise en œuvre après P8 ; **conseil en brevets avant le code**
    (quatre fiches de la section 4).

## 11. Changements proposés, chantier par chantier

| Chantier | Changement proposé |
|----------|--------------------|
| P1 (designs non validés) | amendements de la section 8 : colonnes de famille IA, famille de systèmes à budget, index de cases commun, PNJ = système d'autorité, familles de réglages et de commandes |
| P2 | rien ; garder en tête un buffer GPU de foule déclaré par la couche (DEC-148) |
| P3 | un chemin pour dessiner des figurants en très grand nombre (déjà dans le plan d'animation) ; rien de plus |
| P4 | cuisson des tuiles de navigation avec le cuit du monde ; entrées/sorties asynchrones des tuiles ; brevet US 10,702,778 relu |
| P5 | requêtes de scène en lots ; contrôleur de personnage léger ; banc de préparation inclut un PNJ simple |
| P6 | événements d'activation de cellule exposés ; cellules = unités de tuiles de navigation ; `f64` → tuile locale |
| P6 | géométrie de marche (terrain, végétation) exportée vers le générateur de maillage |
| P6 | interface d'intentions IA → animation ; continuum héros-foule ; sauts à cible ; audio : graphe de zones partagé |
| **P6 (nouveau)** | quatre designs de la section 9 ; bancs de la section 12 ; module `pnj-langage` en interface seulement |
| P7 | points d'accroche IA dans l'interface de code de jeu (ordres, source de répliques, objets intelligents) |
| P8 | panneaux et superpositions d'IA dans l'éditeur (maillage, chemins, cônes, niveaux), plus test par scénarios |
| P8 | plafond propre à l'export web (nombre de PNJ, évitement CPU) |
| P8 | accueillir la mise en œuvre de `pnj-langage` sur l'infrastructure de modèles |
| P9 | réplication des PNJ proches un par un ; foule ambiante par graine ; pertinence sur l'index de cases |
| P10 | rien |

## 12. Bancs de préparation proposés

Chaque banc dit son matériel, sa commande et son commit ; un seul à la fois ; aucun chiffre d'ici
ne vaut mesure de notre moteur.

| Banc | Question | Mesure |
|------|----------|--------|
| `bench/nav-generation` | `rerecast`, Recast C++, une version écrite à nous : lequel génère le plus vite, avec quel écart de résultat ? | temps par tuile, mémoire, polygones, déterminisme entre deux exécutions et entre deux processeurs |
| `bench/nav-chemins` | A*, polyanya, tables précalculées, champs de flux : le meilleur compromis ? | requêtes par seconde, longueur du chemin, mémoire par but, latence au premier pas |
| `bench/nav-mise-a-jour` | combien coûte une tuile regénérée et un drapeau de lien ? | temps de régénération, effet sur un PNJ qui marche |
| `bench/evitement` | ORCA CPU SIMD, `dodgy_2d`, RVO2, version GPU : à quel nombre se croisent-ils ? | pas par seconde, 1 à N cœurs, oscillations, collisions résiduelles |
| `bench/foule-120` | combien de PNJ par niveau tiennent sous 1 ms, 120 pas par seconde ? | temps par pas, 99e centile, avec et sans marché de budget |
| `bench/perception` | rayons en lot contre rayons un à un | rayons par pas, retard de détection |
| `bench/pnj-photo` | coût de la photo du monde avec 10 000 et 100 000 PNJ | octets et temps par pas, avec et sans niveaux 2-3 |
| `bench/pnj-decision` | arbre plat, utilité et HTN | décisions par seconde et par cœur, zéro allocation (prouvée) |
| `bench/pnj-langage` | petit modèle local : latence, débit, mémoire vidéo prise, effet sur le rendu | temps de réponse, jetons par seconde, perte d'images par seconde au rendu |

## 13. Questions pour le mainteneur (la recommandation d'abord)

1. **Où placer les PNJ ?** *Recommandé* : P6, après P6, avant P7. Autres choix : répartis dans les
   chantiers existants ; ou après P10.
2. **Combien de PNJ visés ?** *Recommandé* : ne pas fixer un nombre ; fixer un **budget d'IA par
   pas** (défaut proposé : de l'ordre d'1 ms, à fixer par banc), et laisser le nombre monter
   avec la machine (DEC-141). Autre choix : cible chiffrée (par exemple 10 000 PNJ proches,
   100 000 au total) pour guider les bancs.
3. **Modèle de langage.** *Recommandé* : module facultatif, éteint par défaut, interface en P6,
   mise en œuvre après P8. Autres choix : l'écarter du moteur ; ou l'inclure dès P6.
4. **Brevets.** *Recommandé* : un conseil relit les quatre fiches (section 4) avant le design de
   P6, comme DEC-149 et DEC-161. Autre choix : attendre le code.
5. **Libertés de l'IA en réseau.** *Recommandé* : IA système d'autorité, foule ambiante répliquée
   par graine. Autre choix : tout répliquer un par un (simple, très cher).
6. **Bibliothèques Rust.** *Recommandé* : mesurer `rerecast`, `polyanya` et `dodgy_2d` d'abord, et
   écrire nos briques si elles perdent ; ne dépendre d'aucune crate liée à un autre moteur. Autre
   choix : prendre `rerecast` tel quel pour la génération.
7. **Déterminisme.** *Recommandé* : « même binaire, même machine » par défaut ; bit-à-bit entre
   plateformes seulement si le projet le demande (`math.deterministic`). Autre choix : tout
   déterministe, à virgule fixe, au prix de la vitesse.

## 14. Ce qui n'est pas vérifié

- **Aucun chiffre de coût par PNJ, par rayon de perception, ni de durée de génération de tuile**
  publié avec son matériel n'a été trouvé. Les chiffres cités sont des chiffres de *jeux ou de
  papiers*, pas de notre moteur ni de notre machine.
- **Les matériels** de l'évitement sur GPU (2019) et du papier Recast multi-thread (2026) : le
  résumé ne les donne pas ; les textes complets n'ont pas été lus.
- **Les diapositives** de Guerrilla sur HTN, celles de Cournoyer et de Smrček : seuls les résumés
  de pages ont été lus.
- **Les revendications** des brevets US 8,810,590 et US 12,403,402 : non lues (page tronquée) ; la
  revendication 1 de US 10,702,778 : lue en résumé. L'état « actif » est une hypothèse du site.
  Aucune relecture juridique n'a été faite.
- **Les chapitres de Game AI Pro** n'ont été lus qu'en partie (introduction, plan, passages
  cherchés par mots-clés) ; les chiffres cités sont ceux que j'ai vus à l'écran.
- **Les antécédents** (HPA*, polyanya IJCAI 2017, Chenney 2001, connexions hors maillage de
  Detour) : de mémoire ou par résumé.
- **La date et le contenu de la dernière version de Recast C++** : non trouvés dans les pages lues.
- **Le code `unsafe` et les dépendances** des crates citées : non examinés.
- **Les licences de NVIDIA ACE, Inworld, Convai** : non lues (donc non recommandables).
- **Les plateformes autres que celle de mesure** : aucune mesure ; les affirmations « par
  plateforme » sont des inférences.
- **Le moteur de comparaison** : seules ses pages de documentation d'accueil ont été lues ; ce
  qui y manque peut exister ailleurs.
