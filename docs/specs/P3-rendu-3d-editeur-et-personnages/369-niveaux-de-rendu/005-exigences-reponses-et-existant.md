# Niveaux de rendu — 2. Exigences, réponses, existant, face à Unreal, brevets, défauts locaux

Index : [Sommaire et validation](004-niveaux-de-rendu-sommaire-et-validation.md)

Noms. Dans le code, les cinq niveaux s'appellent `minimal`, `low`, `medium`, `high`, `unbounded`
(numéros 0 à 4, fixes). À l'écran et dans les specs, en français : `minimal`, `bas`, `moyen`, `haut`,
`sans plafond`. Les groupes ont un nom de code anglais et un libellé traduit (§3.4, partie 006).

## 2. Exigences reprises des specs

### 2.1 Exigences de la spec `001` (§14)

| Exigence | Réponse | Où |
|---|---|---|
| `EX-1` un niveau est un jeu nommé de valeurs couvrant tous les modules ; sa liste se lit par commande, avec la valeur et le groupe | un niveau = un profil du sélecteur global (`163` §3.5) ; ses valeurs viennent des déclarations ; `render.level.table` les liste toutes, avec groupe, valeur, source effective | §3.3, §3.5 ; §9.1 |
| `EX-2` cinq niveaux communs, plus le sans plafond ; une seule table par module | cinq niveaux, le cinquième est le sans plafond (DEC-363 Q-1) ; la seule table est l'attribut `levels(...)` de chaque réglage | §3.3, §3.5, §3.6 |
| `EX-3` départ selon la machine, sans geste, avant la première image ; le défaut n'est jamais un maximum | `render.level` a un défaut **dérivé** des faits (`163` §3.3), évalué au gel, avant la première image ; machine inconnue : `moyen` ; départ jamais au-dessus de `render.levels.auto_start_max` (défaut `haut`) | §3.9 |
| `EX-4` le choix lit les faits ; aucun score unique ; aucune machine de référence | la table de politique range des **classes de faits** (famille de carte, budget mémoire, mémoire unifiée, capacités, cœurs permis, pixels de sortie, classe d'appareil) | §3.9 |
| `EX-5` processeur et carte séparés, groupe par groupe | chaque groupe déclare son goulot ; une ligne de la table donne un niveau **par groupe** ; une classe de processeur lent baisse seulement les groupes marqués « processeur » | §3.4, §3.9 |
| `EX-6` le choix donne ses raisons, par groupe | `render.level.why` : par groupe, la source qui décide, la ligne de politique et ses faits, ou la règle « inconnue » | §3.10 |
| `EX-7` rien ne bloque une image ; aucune mesure ne risque le pilote | aucun banc chez le joueur ; la règle est pure ; la bascule attend « prêt » sans bloquer | §3.9, §3.11, §5 |
| `EX-8` le choix se refait quand la machine change, jamais si le joueur a fixé son niveau | la règle se **réévalue** à chaque changement de fait ou de version de table ; une valeur du joueur (source utilisateur) l'emporte toujours | §3.10 |
| `EX-9` adaptation : budget dérivé de la cadence visée, hystérésis, événement, pas à chaque image | étage 1 : `032` ; étage 2 : petits pas une fois par période, avec tenue, événement `render.level.adapted` ; étage 3 : proposition | §3.12, §3.13, §3.14 |
| `EX-10` les budgets de la résolution dynamique lisent leurs valeurs du niveau | les réglages `upscale.*` déclarent leurs cinq valeurs par `levels(...)`, reprises de la table de `032` (partie `015`), seule propriétaire ; aucun chiffre ici | §3.5 |
| `EX-11` un changement de niveau ne coupe pas d'image, ne recompile rien | inventaire de `013` + attente de « prêt » + écriture à la frontière ; seuls les groupes changés se refont | §3.11 |
| `EX-12` une valeur masquée dit sa source ; un écart au niveau se voit par groupe | provenance de `163` §3.7 ; `render.level.table` marque chaque valeur qui ne vient pas du profil de son niveau, avec la source qui la masque | §3.10 |
| `EX-13` chaque réglage dans un seul groupe, groupes compréhensibles | quinze groupes fermés ; `163` refuse un réglage de profil hors de son groupe | §3.4 |
| `EX-14` le sans plafond dépasse le natif, sans artifice ; chaque plafond est un réglage | définition interne jusqu'à 2 × la sortie (`032`), distances et budgets de la colonne 4 des specs ; aucun facteur « × 10 » | §3.6 |
| `EX-15` budgets mémoire relatifs à la mémoire lue | enveloppe = part du budget lu (`gpu.memory.budget_bytes`) ; les réserves en Mo des tables deviennent des plafonds bornés par l'enveloppe | §3.7 |
| `EX-16` un nom inconnu est refusé au chargement | la déclaration est dans le code : un nom faux ne compile pas ; un profil **du projet** qui nomme un réglage inconnu est refusé au chargement par `163`, avec le nom | §3.5 |
| `EX-17` coût et qualité publiés par passe et par plateforme | `bench/niveaux-cout` ; résultats rangés avec la table de politique ; `render.level.cost` les lit ; « non mesuré » dit | §3.9, §12 |
| `EX-18` niveau temporaire sans effacer le choix du joueur, retiré exactement | couche d'énergie et de chaleur : entrées passagères de session, jamais sauvées, retirées exactement | §3.13 |
| `EX-19` la description de chaque réglage dit son défaut réel ; aucun réglage sans effet | descriptions générées du schéma (`163`) ; essai `every_level_setting_is_read` : chaque réglage de la table a un lecteur | §12 |
| `EX-20` le film prend le sans plafond et ne touche pas l'éditeur | le film rend son monde isolé, à la portée de son étage de sortie (`367` §3.10), avec `render.level = unbounded` ; rien à restaurer | §3.15 |
| `EX-21` toutes plateformes à égalité ; l'export web fait correspondre chaque niveau | table des chemins (§3.8) ; départ web plafonné à `moyen` | §3.8, §3.16 |

### 2.2 Questions de la spec `001` (§14)

| Question | Réponse | Où |
|---|---|---|
| `Q-1` le sans plafond : niveau 4 ou sixième ? | niveau 4, cinq niveaux en tout (DEC-363) | §3.3 |
| `Q-2` défaut sur machine inconnue | `moyen` (DEC-363) ; réglage `render.levels.unknown_machine_level` | §3.9 |
| `Q-3` noms définitifs | `minimal`, `bas`, `moyen`, `haut`, `sans plafond` à l'écran ; `minimal`, `low`, `medium`, `high`, `unbounded` dans le code ; numéros fixes 0 à 4 ; « mini » n'existe pas | §3.3 ; question D au §13.6 |
| `Q-4` quels groupes ; audio, physique, animation dedans ? | quinze groupes par fonction de coût ; personnages, simulation et son entrent dans la même table, marqués « processeur » | §3.4 |
| `Q-5` faits et table, banc, ou les deux ? | faits lus et table de politique mesurée avant la livraison ; aucun banc chez le joueur (DEC-363) | §3.9 |
| `Q-6` quand refaire le choix | réévaluation à chaque changement de fait ou de version de table ; prise d'effet au prochain point de chargement ; jamais si le joueur a fixé | §3.10 |
| `Q-7` budget global ou par module | par module, fixé par le niveau ; l'arbitre décide seulement l'ordre des pas d'adaptation | §3.12 |
| `Q-8` cadence visée | pas une valeur de niveau : la période de l'écran et `present.cap_hz` (`011`) | §3.12 |
| `Q-9` boucle de résolution dynamique | reste à `032` ; ses valeurs par niveau sont dans la table de `032` ; ce design les range dans le groupe `resolution` (DEC-363) | §3.5 |
| `Q-10` prise d'effet d'un changement | quand toutes les variantes du nouveau niveau sont prêtes ; en attendant, l'ancien reste et l'état dit « en attente » | §3.11 |
| `Q-11` niveaux 3 et 4 sur mobile et web | offerts partout ; départ plafonné : web à `moyen`, mobile par la table (chaleur tenue mesurée) | §3.9, §3.16 |
| `Q-12` choisir au-dessus du conseil | oui, coût et raison affichés ; seul un dépassement de la mémoire fixe qui ferait échouer l'allocation est refusé, avec le nom | §3.7, §3.10 |
| `Q-13` niveau temporaire | oui : couche d'énergie et de chaleur posée par le moteur sur les faits `power.*` ; elle abaisse les bornes de l'adaptation et de la fraction ; elle ne change pas le sélecteur | §3.13 |

### 2.3 Recommandations des études `002` et `003`

| Recommandation | Suite donnée |
|---|---|
| `002` : départ par faits et table par classe, jamais par nom d'appareil | retenue (§3.9) |
| `002` : budgets en fraction du budget lu, plancher réservé, relecture | retenue (§3.7) ; la réservation au système passe par `017` et `010` |
| `002` : trois étages d'adaptation | retenue (§3.12, §3.14) ; l'étage 2 attend la question A (§13.6) pour son défaut |
| `002` : raison et coût visibles avant le choix | retenue (§3.10) |
| `002` : cadence cible tirée de l'écran, pas à 40 images par seconde | tenue par `011` et `032` ; ce design ne fixe aucune cadence |
| `003` : sans plafond = levée des plafonds ; échantillons au film | retenue (§3.6, §3.15) |
| `003` : préparer toutes les valeurs atteintes avant une bascule | retenue (§3.11) |
| `003` : adaptation coupable par le joueur, essais de 15 minutes | retenue (`render.levels.adapt.enabled`, `bench/niveaux-chaleur`) |

### 2.5 Décisions du mainteneur reprises

| Décision | Effet ici |
|---|---|
| DEC-363 | cinq niveaux, le sans plafond est le cinquième ; `moyen` sur machine inconnue ; faits et table mesurée, aucun banc chez le joueur ; boucle de résolution à `032` |
| DEC-348 | cinq niveaux dans toutes les specs ; `032` s'aligne |
| DEC-146 | niveau sans plafond du film |
| DEC-336 | résolution dynamique active par défaut en jeu, fixe pour les films |
| DEC-105, DEC-141, DEC-148 | aucune machine supposée ; la machine de mesure n'est qu'un exemple ; tout se lit au démarrage |
| DEC-142 | une valeur de niveau que le matériel ne porte pas prend le chemin bloqué du module, visible |
| DEC-155 | la génération d'images ne compte pas dans le temps mesuré |
| DEC-264 | aucune valeur par niveau des specs voisines n'est retirée ; l'enveloppe les **borne**, elle ne les remplace pas |
| DEC-332 | brevets : on s'en écarte par une autre voie (§2.9) |
| DEC-360 | film permis sur mobile, risque dit : le sans plafond y est permis, jamais au départ |

### 2.6 Ce qui existe déjà et que ce design réutilise

| Existant | Où | Usage ici |
|---|---|---|
| Sélecteurs, profils, `extends`, groupes, refus d'un réglage hors de son groupe | `163` §3.5 | les niveaux **sont** ce mécanisme ; aucun second |
| Défaut dérivé d'une règle pure des faits ; suivi et prise d'effet | `163` §3.3, §3.10 | `render.level` a pour défaut `start_level_rule` |
| Faits `cpu.*`, `memory.*`, `power.*`, `device.class` ; faits dérivés | `163` §3.6 | entrées de la règle de départ et de la couche d'énergie ; deux faits dérivés publiés ici (§3.7, §3.9) |
| Limite de l'appareil (`fact_limit`) | `163` §3.3 | les plafonds de mémoire de chaque module se resserrent par le fait de l'enveloppe |
| Provenance d'une valeur effective | `163` §3.7 | EX-12 |
| Faits `gpu.*` (budget mémoire, mémoire unifiée, famille, capacités), comptes de mémoire, événements de pression | `010` | enveloppe, règle de départ |
| Période de l'écran, `present.cap_hz` | `011` | budget d'image ; aucune cadence fixée ici |
| Inventaire des variantes de pipeline, « prêt » | `013` §3.6 | bascule sans saccade |
| Fraction, bornes, mégapixels, `fraction_pinned_low_ms`, statut | `032` §3.37 à §3.42 | étage 1 ; proposition |
| Budget unique de la mémoire diffusée, cible, pression | `017` §3.26 | la part non diffusée que l'enveloppe borne |
| Film sur monde isolé, réglages à la portée de son étage | `367` §3.10 | niveau sans plafond du film |
| Page « Niveaux » des réglages | `009-editeur`, lot L8 | porte d'entrée de l'éditeur |

### 2.7 Qui possède quoi

| Chose | Propriétaire |
|---|---|
| Nombre, noms et numéros des niveaux ; liste des groupes, goulot et rang d'impact de chacun | ce design (`t3dd_render_levels`) |
| La forme de la table (attribut `levels(...)`) | ce design la demande ; `163` la porte dans sa dérivation (R-NDR-1) |
| Les cinq valeurs d'un réglage | la spec de son module |
| Le groupe d'un réglage | la spec de son module, dans la liste fermée d'ici |
| La règle de départ, la table de politique et son format, l'outil qui la mesure | ce design |
| L'enveloppe de mémoire (faits dérivés `render.levels.memory.*`) | ce design |
| Le régulateur d'adaptation, la couche d'énergie, les propositions | ce design |
| La boucle de fraction, image par image | `032` |
| La préparation des pipelines | `013` |
| Le choix du joueur | le joueur, par sa source utilisateur |

### 2.8 Face à Unreal, choix par choix

| Unreal fait | Nous faisons | Gain attendu | Banc ou essai |
|---|---|---|---|
| départ à Epic partout sur PC et Mac (CL-1) | départ par faits et table ; `moyen` si inconnu | aucune première minute hors budget | `bench/niveaux-depart` |
| banc à la main, indice ancien à un fil (`NDR-F2`) | aucun banc chez le joueur ; faits par goulot | juste sur toute machine, sans délai | `bench/niveaux-inconnus` |
| sections de texte, noms non vérifiés (`NDR-F11`) | valeurs dans la déclaration ; nom faux ne compile pas | aucun palier muet | `unknown_setting_in_a_level_does_not_compile` |
| douze groupes qui ne suivent pas les coûts (`NDR-F6`) | quinze groupes par fonction, goulot et impact déclarés | le joueur trouve « la lumière » | revue de la table |
| Mo fixes par palier (`NDR-F7`) | enveloppe en part du budget lu | aucun dépassement | `bench/niveaux-memoire` |
| palier le plus haut avec distance × 10 (`NDR-F9`) | sans plafond : définition interne jusqu'à 2 ×, chaque plafond un réglage | C-11 au film | banc de film de `367` |
| changement : recréation de tout, terrain tout marqué (`NDR-F10`) | seuls les groupes changés ; attente de « prêt » | zéro image perdue | `bench/niveaux-bascule` |
| résolution dynamique seule, éteinte, 33,3 ms (`NDR-F3`) | trois étages ; budget tiré de l'écran | moins d'images hors budget | `bench/niveaux-adaptation` |
| valeur masquée sans le dire (`NDR-F5`) | provenance et écart par groupe | le joueur voit pourquoi rien ne change | `masked_value_names_its_source` |
| aucune raison du palier (`NDR-F15`) | `render.level.why` | réponse lisible | `why_names_the_deciding_fact_per_group` |
| film : paliers montés puis restaurés | monde isolé du film à sa valeur | éditeur intact ; deux films à la fois | essai de `367` |
| tables d'appareils à la main (`NDR-F14`) | classes de faits | appareil neuf servi | `bench/niveaux-inconnus` |
| mode d'économie d'énergie en exception de code (CL-7) | couche passagère, retirée exactement | choix du joueur intact | `power_layer_is_removed_exactly` |
| moniteur de l'éditeur qui propose plus bas | proposition partout, jamais appliquée seule, jamais plus haut que le choix | même service, en jeu aussi | `proposal_never_applies_itself` |
| condition de séquence sur le palier d'un groupe | ressource `RenderLevels` lisible par le jeu et par une condition de séquence | parité | `game_reads_the_group_level` |
| mode de détail par objet ; détail de maillage minimal selon la qualité | champ `present_from` lu par le tri de `014` ; `render.lod.min_detail` par niveau (§3.5.1) | objet absent = coût nul ; lisible par commande | `absent_object_costs_nothing` |
| choix de qualité dans une matière, compilé selon le palier courant | nœud de choix par niveau, résolu à la préparation, toutes les branches atteintes à l'inventaire (§3.5.2) | aucune saccade à la bascule (Unreal prépare d'après les valeurs **courantes**, `003` R2) | `every_reached_material_branch_is_in_the_inventory` |
| aucun changement au branchement d'un portable | réévaluation sur `power.on_battery` (§3.10) | niveau tenu sur batterie | `power_source_change_rechooses_the_level` |
| aperçu d'une autre plateforme dans l'éditeur | `render.level.explain` sur un fichier de faits, puis choix dans le monde d'aperçu | sans relancer | `explain_matches_a_forced_machine` |

### 2.9 Brevets lus, et la voie prise

Lecture de `002` §3.8 (résumés et premières revendications ; aucun avis juridique).

| Brevet | Ce qu'il revendique (résumé) | Notre voie |
|---|---|---|
| US 9,811,874 B2 | facteur d'échelle tiré d'une **cadence moyenne** et d'une cadence voulue, par paliers | `032` règle la fraction par un modèle de **temps de carte** ; l'étage 2 lit le temps par image et l'état d'une fraction bloquée en bas, jamais une cadence moyenne |
| US 11,583,769 B2 | baisse de résolution selon le **mouvement** d'éléments | aucun critère de mouvement |
| US 11,413,542 B2 | réglages ajustés **un à un** jusqu'à une cadence cible pour **trouver les réglages optimaux** | aucun banc ni recherche d'optimum chez le joueur ; l'étage 2 glisse dans une **bande fixée par le niveau**, par une suite d'étapes déclarée, pour tenir un budget de temps ; risque noté, lecture qualifiée demandée avant le lot L5 (question C) |
| US 10,591,971 B2 | résolution et cadence d'ombrage **par zone** selon la cadence ou la puissance | aucun réglage par zone d'image piloté par la cadence |

### 2.10 Défauts locaux de la spec

| Défaut | Réponse | Vérification |
|---|---|---|
| `NDR-F1` aucun choix au démarrage | défaut dérivé des faits, avant la première image | `start_level_is_chosen_before_the_first_image` ; `bench/niveaux-depart` |
| `NDR-F2` banc ancien, un score | faits par goulot, table mesurée chez nous | `bench/niveaux-inconnus` |
| `NDR-F3` pas d'adaptation sauf la résolution | étage 2 et proposition ; budget tiré de l'écran | `bench/niveaux-adaptation` |
| `NDR-F4` modèle quadratique de la résolution | réglé par `032` (part fixe et part par pixel) | B11 |
| `NDR-F5` valeur masquée sans le dire | provenance (`setting.get`, `163` §3.7), écart par groupe (`setting.selector.list`) | `masked_value_names_its_source` |
| `NDR-F6` groupes qui ne suivent pas les coûts | quinze groupes par fonction, goulot, impact | revue ; `every_level_setting_has_a_group` |
| `NDR-F7` Mo fixes | enveloppe relative au budget lu | `bench/niveaux-memoire` |
| `NDR-F8` réglages sans effet, aides fausses | aide générée du schéma ; essai qui prouve un lecteur par réglage | `every_level_setting_is_read` |
| `NDR-F9` palier haut non « sans plafond » | §3.6 | `unbounded_has_no_scale_trick` |
| `NDR-F10` changement qui refait tout | bascule par groupe, quand tout est prêt | `only_changed_groups_are_rewritten` ; `bench/niveaux-bascule` |
| `NDR-F11` aucune vérification des noms | valeurs dans la déclaration | `unknown_setting_in_a_level_does_not_compile` |
| `NDR-F12` dépendances cachées entre valeurs | `check` de structure de `163` (REG-6) joué sur les cinq profils au gel ; un profil incohérent est refusé avec les champs | `every_level_profile_passes_its_checks` |
| `NDR-F13` valeurs d'énumération non monotones | les choix se nomment, jamais par numéro ; essai de monotonie pour les nombres déclarés `monotone` | `monotone_settings_never_go_down_with_the_level` |
| `NDR-F14` tables par nom d'appareil | classes de faits | revue de la table de politique |
| `NDR-F15` aucune raison | `render.level.why` | `why_names_the_deciding_fact_per_group` |

### 2.12 Ce qu'Unreal fait bien, et que nous tenons (`001` §13)

| Point | Tenu par |
|---|---|
| un niveau lisible en texte, avec ses raisons | `render.level.table` ; le commentaire de chaque réglage |
| groupes séparés, niveau global, état honnête | sélecteur global et sélecteurs de groupe ; `setting.selector.list` dit l'écart (`163`) |
| facteur limitant par groupe | goulot déclaré par groupe |
| rien écrit si rien ne change ; bornes toujours posées | `163` (aucune notification sans changement) ; bornes du sélecteur |
| moniteur qui ne monte jamais un palier baissé | proposition seulement vers le bas, jamais au-dessus du choix du joueur |
| couche temporaire sans perte | §3.13 |
| préréglages de résolution nommés | `032` (fraction en seizièmes) ; ses valeurs par niveau ici |
| contenu qui s'adapte au palier | ressource `RenderLevels` et condition de séquence |
| aperçu d'une autre plateforme | `render.level.explain` |
| capture de film au plus haut | monde isolé du film au sans plafond |
