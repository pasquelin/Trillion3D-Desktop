# Trillion3D — la cible web, et une source de notions

> Autorité : décisions du mainteneur du 2026-11-16 (DEC-019, DEC-020, DEC-028, DEC-037,
> DEC-057, DEC-060, DEC-071, DEC-072, DEC-073, DEC-077). Trillion3D est le moteur 3D web du mainteneur et son
> éditeur de jeu.

## Énoncé

Trillion3D a **deux rôles**, et pas un de plus :

1. **Il est la cible de l'export web.** Un jeu Trillion3D Desktop s'exporte vers le navigateur par
   lui. C'est une plateforme de sortie, comme le serait une console : on prévoit l'export
   vers elle, rien de plus (DEC-060).
2. **Il donne des notions.** Le mainteneur y a déjà rencontré les difficultés du LOD, du
   HLOD, de l'optimisation des triangles, des reflets, de la lumière indirecte, et il y
   a construit un éditeur. Ces leçons servent à Trillion3D Desktop.

**Il n'est ni un modèle ni un plafond.** Le moteur natif doit être bien plus puissant
qu'un moteur web, et faire **mieux que l'app de référence dans tous les cas**. Rien de ce que le
navigateur impose ne bride le natif : **on ne bride qu'à l'export**, selon ce que le
moteur web sait faire.

## Deux bases d'étude, deux traitements

| | L'app de référence | Trillion3D |
|---|--------|------------|
| À qui est-ce ? | à un tiers | au mainteneur |
| Pourquoi le lire ? | comprendre, pour faire mieux | connaître la cible web ; tirer les leçons de ce qui a marché et de ce qui a posé problème |
| Est-ce la barre à dépasser ? | **oui, dans tous les cas** | non : le natif vise bien plus haut |
| Peut-on faire pareil ? | **jamais** | permis pour ce qui est du mainteneur, jamais obligatoire ; jamais pour ce qu'il tient de l'app de référence (DEC-071) |
| Peut-on reprendre ses noms ? | **jamais** | rien n'y oblige : le moteur a ses noms (DEC-060) ; ceux que Trillion3D tient de l'app de référence n'entrent jamais |
| Où ses noms apparaissent-ils ? | dans les specs et les rapports | dans les études, et dans l'export web, qui traduit nos noms vers les siens |
| Ses valeurs de réglage ? | un point de comparaison | des indices ; nos défauts se mesurent en natif |

## Ce qu'est Trillion3D

| Partie | Rôle |
|--------|------|
| Le moteur | un compilateur d'assets natif en Rust, un runtime WebGPU en TypeScript, géométrie virtualisée, physique Jolt en WebAssembly, un banc qui prouve chaque chiffre |
| L'éditeur | un éditeur de jeu dans le navigateur ; chaque capacité est une action d'un registre, exposée par MCP |

Son emplacement sur la machine est écrit dans `.ue-ref/chemins.md`, non versionné.
Trillion3D se lit ; **il ne se modifie pas depuis ce dépôt**.

## Les études

Chaque étude de Trillion3D est un document du dossier de sa spec, sous `docs/specs/`. Elle décrit ce qui
existe, avec ses valeurs et son journal des difficultés, puis liste des exigences
(`EX-#`) et des questions (`Q-#`). Ces exigences sont des **propositions de l'agent
lecteur** : le design les pèse, il n'y est pas tenu.

Les noms en `….md` de cette section datent d'avant le classement des specs en dossiers `docs/specs/P#-<chantier>/NNN-<sujet>/`. Ces fichiers n'existent plus sous ce nom : cherche la spec par son sujet (`ls docs/specs/P#-*/`).

| Étude | Contenu | Designs qui la lisent |
|-------|---------|-----------------------|
| `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/002-etudes-trillion3d-geometrie-et-lod.md` | optimisation des triangles, LOD, HLOD, pages et résidence, format, journal des difficultés | `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` |
| `trillion3d-mires-et-niveaux-de-detail.md` | les mires du moteur web (scènes d'essai : traînées, lumière indirecte, mires dures, coût et cadence), comment elles sont mesurées et lancées, le compilateur d'assets et les couches du HLOD, une proposition de mires pour le moteur natif (DEC-285) | le design des mires (à écrire), `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/021-geometrie-a-detail-infini/010-geometrie-a-detail-infini-sommaire-et-validation.md` |
| `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/009-etudes-trillion3d-lumiere-et-reflets.md` | passes d'une frame, ombres, lumière indirecte, reflets, post-traitement, journal des difficultés | `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/015-eclairage-et-matieres/016-eclairage-et-matieres-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/032-image-temporelle-et-montee-en-resolution/007-image-temporelle-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/008-ombres-ciel-et-image-sommaire-et-validation.md`, `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md`, `docs/specs/P10-rendu-avance/025-ombres-detaillees/006-ombres-detaillees-sommaire-et-validation.md`, `docs/specs/P10-rendu-avance/022-eclairage-global/004-eclairage-global-sommaire-et-validation.md` |
| `trillion3d-niveaux-de-rendu.md` | niveaux de rendu, table des valeurs par niveau, choix et adaptation, budgets | `docs/specs/P3-rendu-3d-editeur-et-personnages/369-niveaux-de-rendu/004-niveaux-de-rendu-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`, et tout design de rendu |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/028-etudes-trillion3d-interface.md` | charte visuelle, règles des panneaux, composants, interaction, langues, interface en jeu | `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/039-interface-en-jeu-sommaire-et-validation.md` |
| `trillion3d-actions-et-mcp.md` | registre d'actions, historique, document comme vérité, pont MCP : un mécanisme, pas un catalogue de noms | la spec `P1-coeur-du-moteur/007-commandes-et-pilotage/`, la spec `P1-coeur-du-moteur/006-scenes-et-sauvegarde/` (document de scène), la spec `P3-rendu-3d-editeur-et-personnages/009-editeur/`, `mode-play.md`, `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/015-etudes-trillion3d-export-web.md` | document de niveau, formats, SDK, logique de jeu, export | `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`, `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md`, la spec `P7-code-de-jeu/029-script-et-code-de-jeu/` |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/005-trillion3d-particules.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/013-trillion3d-terrain-et-vegetation.md` | particules, terrain, végétation (DEC-139) | `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/011-particules-sommaire-et-validation.md` (P6b), `terrain.md` et `docs/specs/P6-monde-animation-audio-terrain-foules-film/030-terrain-et-vegetation/026-vegetation-arbres-placement-et-lointain.md` (P6c) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/001-trillion3d-sequenceur-et-navigation.md` | séquenceur (chantier P6e, DEC-182) et navigation (chantier P6d, DEC-170) | la spec `P6-monde-animation-audio-terrain-foules-film/367-sequenceur-et-navigation/` |

Ces documents sont des lectures faites par des agents, jamais relues par un humain. Des
relectures par agents, le 2026-11-16, ont contrôlé un échantillon d'un peu plus de cent
vingt de leurs affirmations dans le source de Trillion3D,
corrigé celles qui étaient fausses, reformulé leurs exigences en propositions, et ajouté
à chacune une section « Ce qui vient de l'app de référence : ne se reprend pas ». Ils portent
`[à vérifier]` là où la lecture est incomplète, et « origine à établir » là où la
provenance d'un nom ou d'une valeur n'a pas pu être fixée.

## Obligations

| Id | Obligation |
|----|------------|
| **T3D-1** | **Lire avant de concevoir.** L'architecte d'un design listé ci-dessus lit ses études, avec les specs. |
| **T3D-2** | **S'en instruire, pas s'y limiter.** Le design dit ce qu'il a appris de Trillion3D. Sa cible reste de faire mieux que l'app de référence, en natif, mesure à l'appui. S'écarter de Trillion3D ne demande aucune justification. |
| **T3D-3** | **On ne bride qu'à l'export.** Aucune limite du navigateur n'entre dans le moteur natif. C'est l'export web qui réduit, convertit ou retire ce que Trillion3D ne sait pas faire. |
| **T3D-4** | **Les difficultés deviennent des tests.** Chaque difficulté du journal d'une étude qui concerne aussi le natif a son cas de test ou son banc. Le design cite la difficulté et le test qui la couvre. |
| **T3D-5** | **Des niveaux de rendu comme Trillion3D : le mécanisme, pas l'échelle.** Des niveaux nommés, des groupes réglables séparément, un choix automatique selon l'appareil. Le natif ajoute des niveaux au-dessus ; l'export fait correspondre chaque niveau à ce que le web sait faire. Le nombre de niveaux, leur échelle, le découpage en groupes et leurs valeurs, que l'étude établit venir de l'app de référence, ne se reprennent pas : le design choisit les siens (DEC-071). Les étiquettes des niveaux, dont l'étude n'a pas pu établir l'origine, n'engagent pas le moteur, qui a ses noms (DEC-060). |
| **T3D-6** | **Le même style d'interface.** L'éditeur de Trillion3D Desktop suit la charte visuelle, les règles de panneaux et les composants de Trillion3D (DEC-019). Cela vaut pour l'aspect et le comportement. **Amendée par DEC-081 pour l'éditeur** : les panneaux, la disposition par défaut et les libellés affichés sont ceux de l'éditeur web tels qu'ils sont le jour du design (on ne réinvente pas une interface qui existe) ; un libellé qui viendrait encore de l'app de référence ce jour-là est signalé à la porte du design, pas renommé d'office ; les menus sont ceux du système, sur chaque système, jamais dessinés dans l'en-tête de la fenêtre (DEC-272, qui remplace sur ce point DEC-081) ; ce que la fenêtre du système offre déjà ne se redessine pas. **L'éditeur est une application de bureau, pas une page web (DEC-275)** : c'est une application native qui utilise le système : ce que le système sait faire vient du système (les fenêtres, dont les réglages, les dialogues, les fenêtres flottantes et les panneaux détachés ; le menu de l'application ; le menu du clic droit ; les notifications ; les boîtes de fichiers ; les alertes) ; ce qu'il n'a pas mais qui s'ouvre par-dessus le contenu (une liste déroulante, un sélecteur de couleur) s'ouvre dans une fenêtre du système (« pop up = window ») ; rien n'est dessiné flottant dans la fenêtre qui l'ouvre ; l'en-tête de chaque fenêtre est le nôtre, comme celui de la fenêtre principale, sans la barre de titre native, les boutons de fenêtre du système posés dedans ; ce que l'éditeur web fait seulement parce qu'il vit dans un navigateur ne se transpose pas. Seuls les identifiants du code restent à nous (DEC-018, DEC-060). |
| **T3D-7** | **Nos noms d'actions ; la correspondance à l'export.** Trillion3D Desktop nomme ses commandes lui-même (DEC-018, DEC-060). Aucun alignement de noms ou d'arguments avec Trillion3D n'est demandé au moteur. La table qui relie une commande de Trillion3D Desktop à l'action équivalente de Trillion3D appartient à l'export web, et vit dans `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md`. *Réécrit le 2026-11-16 : remplace l'ancien « même vocabulaire d'actions » (DEC-054).* |
| **T3D-8** | **Exportable, sans surprise.** Le sous-ensemble exportable est défini. Une commande dit, avant tout export, ce qui sera gardé, réduit ou perdu. Rien n'est perdu en silence. |
| **T3D-9** | **Ses valeurs sont des indices.** Une valeur de réglage de Trillion3D peut servir de point de départ. La valeur par défaut de Trillion3D Desktop vient d'une mesure, ou d'une règle lue sur le matériel quand il en dépend ; la machine de mesure du moment n'en donne qu'un exemple (REG-3, DEC-105, DEC-148). Cela vaut aussi pour ce dont l'origine n'est pas établie (DEC-073) ; jamais pour ce qui est établi venir de l'app de référence (T3D-10). |
| **T3D-10** | **Nos noms, même ici.** Un nom, une valeur par défaut ou une architecture que Trillion3D tient de l'app de référence n'entre pas dans Trillion3D Desktop (DEC-037). Le contrôle du vocabulaire s'applique à tout le code, quelle que soit la provenance. |
| **T3D-11** | **Relire avant de s'en servir.** Trillion3D évolue, et ce qu'il tenait de l'app de référence y est en cours de correction. Chaque étude porte sa date de lecture ; le chantier qui s'en sert commence par la remettre à jour, surtout pour la lumière indirecte et les ombres. |
| **T3D-12** | **Lecture seule.** Si Trillion3D Desktop a besoin d'un changement dans Trillion3D, le design le décrit comme demande au mainteneur, qui le réalise lui-même (DEC-055). Aucun agent ne modifie Trillion3D. |
| **T3D-13** | **Compléter plutôt que deviner.** Si une étude ne répond pas, l'agent relit Trillion3D et complète l'étude, comme on complète une spec. |
| **T3D-14** | **Son code Rust peut servir, pour ce qui est du mainteneur.** Le compilateur d'assets de Trillion3D est en Rust : c'est l'outil naturel de l'export web. Pour le natif, le design est libre de s'en servir ou non, à une condition : une crate dont une partie est reprise de l'app de référence ne s'importe pas telle quelle, et la partie reprise se reconçoit (DEC-071). C'est le cas du simplificateur et de la forme de la hiérarchie de clusters de sa crate de géométrie. Sa bibliothèque de maths n'est pas versée dans le dépôt (DEC-122, qui remplace DEC-109 et précise DEC-072) : `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` prend, calcul par calcul, la forme la plus rapide mesurée, et réécrit chez nous, sous nos noms, ses méthodes qui gagnent hors du bruit. *Amendé le 2026-11-16.* À l'export, ce compilateur est lancé comme un programme séparé : rien de lui n'est lié ni copié dans ce dépôt (DEC-077). |

## Ce que Trillion3D tient de l'app de référence

Les études le relèvent : une partie de Trillion3D a été écrite en prenant l'app de référence pour
référence. Dans le rendu, des noms, des valeurs par défaut, et l'architecture de la
lumière indirecte et des ombres en viennent. Dans l'éditeur aussi : la disposition des
panneaux, leurs noms, les modes et une bonne part du vocabulaire des actions. Le
mainteneur les corrige et les renomme en ce moment dans Trillion3D, et la règle est la
même partout : **L'app de référence reste une référence, pas un projet à copier** (DEC-037).

Chaque étude rassemble ce qu'elle a pu identifier dans sa section « Ce qui vient
de l'app de référence : ne se reprend pas ». Ce qui y est marqué « origine à établir » se traite comme
la troisième ligne ci-dessous.

| Ce qui vient de Trillion3D | Traitement |
|----------------------------|------------|
| Ce que le mainteneur a mesuré, corrigé ou réglé lui-même : ses écarts à la référence, son journal des difficultés, ses tests, le mécanisme de ses niveaux de rendu | des notions utiles, à peser dans le design |
| Un nom, une valeur par défaut, une architecture ou du code que Trillion3D tient de l'app de référence | **jamais repris** (T3D-10, DEC-071) : on s'en inspire pour faire mieux, on ne copie pas |
| Un nom, une valeur ou une architecture dont l'origine n'est pas établie | un indice permis : un point de départ possible, à mesurer avant tout usage (T3D-9, DEC-073). Dès qu'une lecture établit qu'il vient de l'app de référence, la ligne du dessus s'applique. |

## Ce que cela impose à chaque livrable

| Livrable | Obligation |
|----------|------------|
| Design | Une table « Notions tirées de Trillion3D » : la leçon ou le réglage, ce que le design en fait, le test qui couvre la difficulté. Une table « Export web » : ce que ce système garde, réduit ou perd quand le jeu part vers le navigateur. |
| Code | Aucune limite du web dans le moteur natif. Les conversions vivent dans l'export. |
| Banc | Les difficultés du journal qui concernent le natif ont leur scène de non-régression. |
| Rapport | Ce que le natif fait de mieux que l'app de référence, mesure à l'appui ; ce que l'export web réduit. |

## Qui écrit les études

Le rôle lecteur-spec. Une étude suit les mêmes interdits qu'une spec sur l'app de référence : aucun
nom de fichier ni de symbole de l'app de référence. Elle peut citer librement les noms de Trillion3D.

Une étude rédige ses exigences `EX-#` comme des **propositions** (« Proposition : … »,
« À peser : … »), jamais comme des obligations. Une limite du navigateur s'y écrit comme
une règle de l'export (« à l'export web : … »), jamais comme une exigence du moteur.
