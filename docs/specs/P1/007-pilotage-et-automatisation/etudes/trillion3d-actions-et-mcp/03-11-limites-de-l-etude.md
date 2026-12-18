# Trillion3D : le modèle d'actions, l'historique et le pont MCP — partie 3/3
Index : [trillion3d-actions-et-mcp.md](../trillion3d-actions-et-mcp.md)

## 11. Limites de l'étude

Non lu, non vérifié ou non exécuté (`[à vérifier]`) :

- **Aucun code n'a été exécuté.** Les comptages d'actions sont des `grep` ; ils ne valent qu'à un ordre de grandeur près (le motif rate les noms construits ; le cache de 474 outils est du 6 novembre). Le catalogue réel au moment de l'exécution n'a pas été listé.
- **La fusion de deux éditions d'agent de même id** (section 4.6) est un constat de lecture (`editLevel`, `merges`, `runCoalescing`), confirmé par une seconde lecture, non exécuté et sans test lu.
- **Aucun schéma d'arguments n'est reproduit.** L'étude décrit un **mécanisme**, pas un **catalogue** : une quinzaine d'actions seulement ont été lues sur environ 600 ; les schémas d'entrée, les formes de résultat et les effets des autres ne sont pas relevés. Elle ne suffit pas pour dresser la liste des commandes de Desktop ni leurs arguments.
- **Les actions elles-mêmes** : une quinzaine seulement lues (`level.addActor(s)`, `updateActor`, `setTransform`, `undo/redo`, `files.delete`, `dataTable.addRow`, `compile.model`, `editor.*`, `viewport.screenshot`, `play.*`, `task.*`, `history.*`, `job.*`, `cost.estimate`). Les ~600 autres (image, séquence, terrain, matière, feuillage, personnages, GUI) n'ont pas été ouvertes : leur granularité de pas d'annulation et leur forme de résultat peuvent différer.
- **Pas lus** : `src/runtime/` (jeu, scripts QuickJS, physique), `src/engine/viewport.ts` en détail (seul le point d'entrée du sync), le compilateur natif et `bridge/compile.ts` au-delà de l'en-tête, `src/features/sequencer/` (hors `jointHistory`), le moteur lui-même (`Trillion3D-Motor`), le site, les paquets `@pasquelin/panels` et ADS.
- **L'audit de parité** (`docs/fr/audit-parite.md`, 5 novembre) est antérieur à la décision du 7 novembre qui sépare l'éditeur d'ADS ; ses chiffres (66 actions web, 310 d'ADS) et sa proposition de paquet partagé `t3d-actions` sont historiques, non à jour. Je n'ai pas lu le registre d'ADS.
- **Aucune règle de permission** n'a été trouvée ; l'absence est établie sur les fichiers du pont et du registre lus, pas sur tout l'éditeur.
- **Rejeu et export de session** : une recherche de `replay`, `macro`, `recordActions` n'a rien donné d'applicable ; absence non prouvée ailleurs.
- **Le paquet `packages/trillion3d-mcp/dist`** (bundle) n'a pas été lu, seulement son `README.md` et son `package.json`.
- Les textes en 15 langues n'ont pas été lus ; seules leurs gardes l'ont été.

### Sources lues

Racine : `Trillion3D-Editor/` (nommé « éditeur » ci-dessous).

**Documents**

1. `README.md` : promesse, commandes, tableau des documents.
2. `AGENTS.md` : contrat des agents, protocole de session, architecture, conventions, règle sur le nom du moteur de référence.
3. `CONTRIBUTING.md` : ce qu'un changement respecte (toute capacité = une action).
4. `docs/fr/architecture.md` : sections Le principe, Les actions, Les Détails et l'historique, Le moteur, L'IA.
5. `docs/fr/mcp.md` : connexion, outils du pont, sécurité, modules, tâches longues, variables.
6. `docs/en/mcp.md` : en-tête seulement (équivalent anglais).
7. `docs/fr/audit-parite.md` : sections 1, 2.1-2.2, 4 (registres d'actions ADS ↔ web), historique de la décision de parité.
8. `docs/fr/dependances.md` : règles de grisure (en-tête).
9. `docs/fr/ecarts-moteur.md` : format Constat / En attendant / À ajouter au moteur (en-tête).

**Registre et exécution**

10. `src/core/actions/registry.ts` : défauts, `runAction`, `settle`, `toolDescriptors`, sources, risques, modules.
11. `src/core/actions/catalog.ts` : liste des familles, `registerAllActions`.
12. `src/core/actions/catalog.test.ts` : gardes du catalogue.
13. `src/core/actions/answer.test.ts` : `null`, `{done:true}`, geste annulé.
14. `src/core/actions/actionInProgress.test.ts` : nom du pas.
15. `src/core/actions/moduleRefusal.test.ts` : module éteint.
16. `src/core/actions/refusalLog.test.ts` : refus dit à la personne.
17. `src/features/level/actions.ts` : `level.addActor(s)`, `updateActor`, `setTransform`, `undo/redo`, `find`, ids de commande.
18. `src/features/editor/actions.ts` : `editor.state`, `listActions`, `readLog`, `help`.
19. `src/features/viewport/actions.ts` : `viewport.screenshot`.
20. `src/features/play/actions.ts` : `play.state`, `play.screenshot`, `clearSave`.
21. `src/features/shell/taskActions.ts` : `tasks.list`, `task.wait`, `task.cancelLocalTask`.
22. `src/features/history/actions.ts` : `history.list/undoTo/clear`.
23. `src/features/history/historySources.ts` : un historique par famille de document.
24. `src/features/content/fileWriteActions.ts` : `files.delete` vers `.trash`, `files.restore`.
25. `src/features/dataTable/actions.ts` : `dataTable.addRow`, « un pas annulable ».
26. `src/features/compile/actions.ts` : `compile.model` démarre et rend un identifiant.
27. `src/features/generation/actions.ts` : `cost.estimate`, `job.waitForCloudGeneration`, `job.cancelCloudGeneration`.
28. `src/features/modules/moduleOff.ts` : phrase de refus d'un module éteint.
29. `src/features/sequencer/jointHistory.ts` : ⌘Z joint scène + séquence.
30. `src/features/shell/menus.test.ts` : infobulles, parité Actor / Place.
31. `src/features/shell/menuRunner.ts` : `runEntry`, `entryUnavailable`, « pas construit ».
32. `src/features/shell/commands.ts` : entrées de menu qui demandent une personne, `copyActions`.
33. `src/features/shell/BridgeStatus.tsx`, `src/features/log/ActivityListMessage.tsx` : indicateur IA, journal nommé d'après le titre de l'action.
34. `src/features/settings/McpSettings.tsx`, `mcpConnection.ts` : commande de connexion, nombre d'actions.

**Historique, document, projection**

35. `src/core/history.ts` : commandes, pile, `composed`, `runCoalescing`, `markOf`.
36. `src/core/historySteps.ts` : `jumpTo`, `cleared`, `createKeyedHistory`, `GestureCancelled`.
37. `src/core/gesture.ts` : jeton de geste, attente d'un agent, annulation en cours de glisser.
38. `src/core/gesture.test.ts`, `src/core/historySteps.test.ts` : titres des cas.
39. `src/stores/level.ts` : `editLevel`, documents parqués, `savedMark`.
40. `src/stores/tasks.ts` : tâches longues, 20 fins gardées.
41. `src/model/level.ts` : en-tête, format, version, unités.
42. `src/model/edits.ts` : éditions pures, `patchedActor`, `patchedFields`.
43. `src/model/project.ts`, `src/vfs/types.ts` : manifeste, rôles, système de fichiers abstrait.
44. `src/runtime/levelSync.ts` : projection par diff.
45. `src/helpers/ids.ts` : identifiants issus de l'horloge et du hasard.
46. `src/features/document/documentKinds.ts` : un historique par genre de document (en-tête).

**MCP, pont, WebMCP**

47. `bridge/server.ts`, 48. `bridge/http.ts`, 49. `bridge/hub.ts`, 50. `bridge/mcp.ts`, 51. `bridge/stdio.ts`, 52. `bridge/access.ts`, 53. `bridge/results.ts` : le pont en entier ; 54. `bridge/compile.ts` : en-tête et recherche du binaire ; 55. `bridge/access.test.ts`, `results.test.ts`, `wire.test.ts` : titres des cas.
56. `bridge/.cache/tools.json` : instantané du 6 novembre, 474 outils, comptes par famille et par risque.
57. `src/mcp/protocol.ts` : protocole page ↔ pont en entier.
58. `src/mcp/bridgeClient.ts` : côté page, reconnexion, consentement.
59. `src/mcp/webmcp.ts`, `src/mcp/activity.ts` : WebMCP, `window.trillion3d`, indicateur d'activité.
60. `src/mcp/protocol.test.ts`, `bridgeClient.test.ts`, `webmcp.test.ts` : titres des cas.
61. `packages/trillion3d-mcp/README.md`, `package.json` : le paquet npm.
62. `scripts/build-bridge-package.ts`, `scripts/engine-schema.ts` : bundle du pont ; génération du schéma moteur.

**Gardes**

63. `src/known-keys.i18n.test.ts`, `src/dynamic-keys.i18n.test.ts`, `src/no-hardcoded-text.test.ts`, et le garde de références interdites (section 9.4) : gardes de texte et de références interdites.
64. `src/main.tsx` : démarrage, écouteur `onAction`, `registerAllActions`, `startBridgeClient`, `registerWebMcp`.
