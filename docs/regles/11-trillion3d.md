# Trillion3D — la cible web, et une source de notions

> Autorité : décisions du mainteneur du 2026-11-16 (DEC-019, DEC-020, DEC-028, DEC-037,
> DEC-057). Trillion3D est le moteur 3D web du mainteneur et son éditeur de jeu.

## Énoncé

Trillion3D a **deux rôles**, et pas un de plus :

1. **Il est la cible de l'export web.** Un jeu Trillion3D Desktop s'exporte vers le navigateur par
   lui.
2. **Il donne des notions.** Le mainteneur y a déjà rencontré les difficultés du LOD, du
   HLOD, de l'optimisation des triangles, des reflets, de la lumière indirecte, et il y
   a construit un éditeur. Ces leçons servent à Trillion3D Desktop.

**Il n'est ni un modèle ni un plafond.** Le moteur natif doit être bien plus puissant
qu'un moteur web, et faire **mieux qu'Unreal dans tous les cas**. Rien de ce que le
navigateur impose ne bride le natif : **on ne bride qu'à l'export**, selon ce que le
moteur web sait faire.

## Deux bases d'étude, deux traitements

| | Unreal | Trillion3D |
|---|--------|------------|
| À qui est-ce ? | à un tiers | au mainteneur |
| Pourquoi le lire ? | comprendre, pour faire mieux | connaître la cible web ; tirer les leçons de ce qui a marché et de ce qui a posé problème |
| Est-ce la barre à dépasser ? | **oui, dans tous les cas** | non : le natif vise bien plus haut |
| Peut-on faire pareil ? | **jamais** | permis, jamais obligatoire |
| Peut-on reprendre ses noms ? | **jamais** | oui, sauf ceux qu'il tient lui-même d'Unreal |
| Ses valeurs de réglage ? | un point de comparaison | des indices ; nos défauts se mesurent en natif |

## Ce qu'est Trillion3D

| Partie | Rôle |
|--------|------|
| Le moteur | un compilateur d'assets natif en Rust, un runtime WebGPU en TypeScript, géométrie virtualisée, physique Jolt en WebAssembly, un banc qui prouve chaque chiffre |
| L'éditeur | un éditeur de jeu dans le navigateur ; chaque capacité est une action d'un registre, exposée par MCP |

Son emplacement sur la machine est écrit dans `.ue-ref/chemins.md`, non versionné.
Trillion3D se lit ; **il ne se modifie pas depuis ce dépôt**.

## Les études

Chaque étude de Trillion3D est un document de `docs/references/`. Elle décrit ce qui
existe, avec ses valeurs et son journal des difficultés, puis liste des exigences
(`EX-#`) et des questions (`Q-#`). Ces exigences sont des **propositions de l'agent
lecteur** : le design les pèse, il n'y est pas tenu.

| Étude | Contenu | Designs qui la lisent |
|-------|---------|-----------------------|
| `trillion3d-geometrie-et-lod.md` | optimisation des triangles, LOD, HLOD, pages et résidence, format, journal des difficultés | `renderer.md`, `assets.md`, `monde.md`, `geometrie-virtualisee.md` |
| `trillion3d-lumiere-et-reflets.md` | passes d'une frame, ombres, lumière indirecte, reflets, post-traitement, journal des difficultés | `eclairage.md`, `upscaling.md`, `ombres-virtuelles.md`, `illumination-globale.md` |
| `trillion3d-niveaux-de-rendu.md` | niveaux de rendu, table des valeurs par niveau, choix et adaptation, budgets | `niveaux-de-rendu.md`, `reglages.md`, et tout design de rendu |
| `trillion3d-interface.md` | charte visuelle, règles des panneaux, composants, interaction, langues, interface en jeu | `editeur.md`, `interface-de-jeu.md` |
| `trillion3d-actions-et-mcp.md` | registre d'actions, historique, document comme vérité, pont MCP | `commandes.md`, `editeur.md`, `mode-play.md` |
| `trillion3d-export-web.md` | document de niveau, formats, SDK, logique de jeu, export | `export-web.md`, `assets.md`, `code-de-jeu.md` |
| `trillion3d-particules.md`, `trillion3d-terrain-et-vegetation.md`, `trillion3d-sequenceur-et-navigation.md` | sujets encore sans chantier (question O-3) | à fixer avec leur chantier |

Ces documents sont des lectures faites par des agents, non relues par un humain. Ils
portent `[à vérifier]` là où la lecture est incomplète.

## Obligations

| Id | Obligation |
|----|------------|
| **T3D-1** | **Lire avant de concevoir.** L'architecte d'un design listé ci-dessus lit ses études, avec les specs. |
| **T3D-2** | **S'en instruire, pas s'y limiter.** Le design dit ce qu'il a appris de Trillion3D. Sa cible reste de faire mieux qu'Unreal, en natif, mesure à l'appui. S'écarter de Trillion3D ne demande aucune justification. |
| **T3D-3** | **On ne bride qu'à l'export.** Aucune limite du navigateur n'entre dans le moteur natif. C'est l'export web qui réduit, convertit ou retire ce que Trillion3D ne sait pas faire. |
| **T3D-4** | **Les difficultés deviennent des tests.** Chaque difficulté du journal d'une étude qui concerne aussi le natif a son cas de test ou son banc. Le design cite la difficulté et le test qui la couvre. |
| **T3D-5** | **Des niveaux de rendu comme Trillion3D.** Des niveaux nommés, des groupes réglables séparément, un choix automatique selon l'appareil. Le natif ajoute des niveaux au-dessus ; l'export fait correspondre chaque niveau à ce que le web sait faire. |
| **T3D-6** | **Le même style d'interface.** L'éditeur de Trillion3D Desktop suit la charte, les règles de panneaux et les composants de Trillion3D (DEC-019). |
| **T3D-7** | **Le même vocabulaire d'actions.** Même convention de nommage ; même nom et mêmes arguments quand une action existe des deux côtés, pour qu'un agent pilote les deux éditeurs (DEC-054). |
| **T3D-8** | **Exportable, sans surprise.** Le sous-ensemble exportable est défini. Une commande dit, avant tout export, ce qui sera gardé, réduit ou perdu. Rien n'est perdu en silence. |
| **T3D-9** | **Ses valeurs sont des indices.** Une valeur de réglage de Trillion3D peut servir de point de départ. La valeur par défaut de Trillion3D Desktop se mesure sur la machine de référence (REG-3). |
| **T3D-10** | **Nos noms, même ici.** Un nom, une valeur par défaut ou une architecture que Trillion3D tient d'Unreal n'entre pas dans Trillion3D Desktop (DEC-037). Le contrôle du vocabulaire s'applique à tout le code, quelle que soit la provenance. |
| **T3D-11** | **Relire avant de s'en servir.** Trillion3D évolue, et ce qu'il tenait d'Unreal y est en cours de correction. Chaque étude porte sa date de lecture ; le chantier qui s'en sert commence par la remettre à jour, surtout pour la lumière indirecte et les ombres. |
| **T3D-12** | **Lecture seule.** Si Trillion3D Desktop a besoin d'un changement dans Trillion3D, le design le décrit comme demande au mainteneur, qui le réalise lui-même (DEC-055). Aucun agent ne modifie Trillion3D. |
| **T3D-13** | **Compléter plutôt que deviner.** Si une étude ne répond pas, l'agent relit Trillion3D et complète l'étude, comme on complète une spec. |
| **T3D-14** | **Son code Rust peut servir.** Le compilateur d'assets de Trillion3D est en Rust : c'est l'outil naturel de l'export web. Pour le natif, le design est libre de s'en servir ou non. |

## Ce que Trillion3D tient d'Unreal

Les études le relèvent : une partie du rendu de Trillion3D a été écrite en prenant
Unreal pour référence. Des noms, des valeurs par défaut, et l'architecture de la lumière
indirecte et des ombres en viennent. Le mainteneur les corrige en ce moment dans
Trillion3D, et la règle est la même partout : **Unreal reste une référence, pas un
projet à copier** (DEC-037).

| Ce qui vient de Trillion3D | Traitement |
|----------------------------|------------|
| Ce que le mainteneur a mesuré, corrigé ou réglé lui-même : ses écarts à la référence, son journal des difficultés, ses tests, ses niveaux de rendu | des notions utiles, à peser dans le design |
| Un nom, une valeur par défaut ou une architecture que Trillion3D tient d'Unreal | **jamais repris** (T3D-10) |
| Une valeur dont l'origine n'est pas établie | un indice, à mesurer avant tout usage (T3D-9) |

## Ce que cela impose à chaque livrable

| Livrable | Obligation |
|----------|------------|
| Design | Une table « Notions tirées de Trillion3D » : la leçon ou le réglage, ce que le design en fait, le test qui couvre la difficulté. Une table « Export web » : ce que ce système garde, réduit ou perd quand le jeu part vers le navigateur. |
| Code | Aucune limite du web dans le moteur natif. Les conversions vivent dans l'export. |
| Banc | Les difficultés du journal qui concernent le natif ont leur scène de non-régression. |
| Rapport | Ce que le natif fait de mieux qu'Unreal, mesure à l'appui ; ce que l'export web réduit. |

## Qui écrit les études

Le rôle lecteur-spec. Une étude suit les mêmes interdits qu'une spec sur Unreal : aucun
nom de fichier ni de symbole d'Unreal. Elle peut citer librement les noms de Trillion3D.
