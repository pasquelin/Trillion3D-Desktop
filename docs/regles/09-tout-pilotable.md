# Règle n°3 — Tout est pilotable : terminal, MCP, UTCP

> Exigence ajoutée par le mainteneur le 2026-11-16, après le brief initial.
> Elle a le même rang que les règles n°1 et n°2 : aucun design n'est valide sans elle.

## Énoncé

**Toute action du moteur, sans exception, doit pouvoir être jouée depuis un terminal,
être gérée par MCP, et être utilisable par une IA via UTCP (Universal Tool Calling
Protocol).**

« Moteur » couvre tout : runtime, éditeur, pipeline d'assets, bancs, outils. Une action
qui n'existe que derrière un bouton, un menu ou un raccourci est un défaut.

Les réglages sont un cas particulier d'état : la règle n°4 (`10-tout-reglable.md`) exige
que chacun se lise et s'écrive par commande, donc par les trois surfaces.

## Exigences

Identifiants stables `PIL-1` à `PIL-13`, à citer dans les designs et les rapports.

| Id | Exigence |
|----|----------|
| **PIL-1** | **Une action = une commande.** Chaque action est déclarée une seule fois : un nom stable, des arguments typés, un résultat typé, une description, des exemples. |
| **PIL-2** | **Trois surfaces, une source.** Chaque commande est appelable depuis le terminal, exposée comme outil MCP, et décrite dans un manuel UTCP. Les trois surfaces sont dérivées de la même déclaration : aucune n'est écrite à la main. |
| **PIL-3** | **L'interface graphique est un client comme les autres.** L'éditeur déclenche les mêmes commandes que le terminal. Aucun chemin de code réservé à l'interface. |
| **PIL-4** | **Lire autant qu'agir.** Tout état observable est interrogeable par commande : scène, entités, composants, assets, réglages, métriques, journaux, captures d'image. Une IA doit pouvoir constater l'effet de ce qu'elle a fait. |
| **PIL-5** | **Sans fenêtre.** Le moteur et l'éditeur démarrent et se pilotent sans interface graphique (mode headless), pour les agents et la CI. |
| **PIL-6** | **Sorties pour machines.** Résultats structurés (JSON), codes d'erreur stables, messages d'erreur qui disent quoi corriger. Une sortie lisible par un humain reste disponible. |
| **PIL-7** | **Découvrable.** La liste des commandes, leurs schémas et leur documentation s'obtiennent par commande. Une IA n'a pas besoin de lire le code pour savoir quoi appeler. |
| **PIL-8** | **Rejouable.** Une suite de commandes enregistrée se rejoue et donne le même résultat. Toute session d'éditeur peut s'exporter en script de commandes. |
| **PIL-9** | **Sûr.** Les commandes destructrices sont marquées, acceptent un essai à blanc, et passent par les transactions (annuler / rétablir). Le transport est local par défaut ; l'accès distant exige une authentification et des portées explicites. Toute connexion d'un agent d'IA par MCP est en lecture seule par défaut (`mcp.grants = observe`) et chaque modification est confirmée ; une option de lancement ou un réglage donne plus de droits à un agent autonome (DEC-216, qui étend DEC-210). Le texte venu d'un document (noms d'objets, textes d'une scène, réglages exportés) est marqué « non fiable » dans les résultats des commandes, et un agent ne se sert d'un outil nouveau qu'après l'accord de l'utilisateur (DEC-152). |
| **PIL-10** | **Sans coût sur le chemin chaud.** Les commandes sont appliquées aux frontières de frame, par les mêmes mécanismes différés que le reste du moteur. Aucun client connecté = aucun coût (D16). Aucune allocation ajoutée dans les systèmes chauds (D4). |
| **PIL-11** | **Parité vérifiée.** Un test de CI échoue si une commande manque dans l'une des trois surfaces, ou si une action de l'interface n'est reliée à aucune commande. |
| **PIL-12** | **Événements.** Un client peut s'abonner aux événements du moteur (changement de scène, fin de cook, erreur, fin de frame de banc) au lieu d'interroger en boucle. |
| **PIL-13** | **Une IA joue aussi.** Pendant une partie (mode Play de l'éditeur, jeu livré en sortie « test »), chaque action d'un joueur s'injecte par commande, par le même chemin que l'entrée réelle ; l'état de la partie se lit par commande ; le temps se met en pause, avance d'un pas, ralentit ou accélère ; une partie s'enregistre et se rejoue à l'identique. Une IA crée, joue pour tester, ajuste, corrige et rejoue (DEC-132). Une sortie « production » n'en embarque rien (DEC-113). |

## Ce que cela impose à chaque livrable

| Livrable | Obligation |
|----------|------------|
| Spec | Section « Actions et états pilotables » : ce qu'un utilisateur ou un outil peut déclencher et lire sur ce système dans l'app de référence, par quel canal, et ce qui n'est accessible que par l'interface ou par du code. |
| Design | Section « Surface de commande » : la liste des commandes et des requêtes que le système expose, leurs arguments, leurs effets, leur caractère destructeur, les événements émis. Un design sans cette section est incomplet. |
| Code | Chaque action livrée est enregistrée comme commande. Le test de parité passe. |
| Exemple | Chaque exemple de `examples/` se lance et se pilote depuis le terminal. |
| Rapport | Ligne « Couverture de commande » : nombre d'actions du chantier, nombre exposées, écart. La cible est 100 %. |
| Banc | Chaque banc se lance par une commande et rend ses résultats en JSON. |

## Où cela vit dans le plan

- Le socle (registre de commandes, schémas, terminal, serveurs MCP et UTCP) est conçu en
  **P1**, dans `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, avec sa propre porte STOP. Il doit exister
  avant tout autre système, puisque chacun y enregistre ses actions.
- Chaque chantier suivant ajoute ses commandes et vérifie la parité.
- **P3b** (premier éditeur) et **P8** (éditeur complet, mode Play) s'appuient dessus :
  le système d'annulation, puis le protocole éditeur ↔ process de jeu, transportent des
  commandes.
- La spec de référence côté de l'app de référence est l'étude de lecture de la spec `pilotage-et-automatisation` (dossier `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/`) : elle
  décrit ce que l'app de référence expose à la console, aux scripts et aux API distantes, et ses trous.

## Ce que fait l'app de référence, et pourquoi cela ne suffit pas

Constats de l'étude de lecture de la spec `pilotage-et-automatisation` (dossier `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/`) et de la spec `editeur` (dossier `docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/`) :

- l'app de référence embarque un serveur MCP, mais c'est un greffon expérimental, réservé à
  l'éditeur, adossé à un registre d'outils qui ne couvre qu'une partie des actions.
  Aucune trace d'UTCP.
- Une dizaine de canaux de pilotage coexistent (console, lignes de commande, scripts,
  contrôle à distance, bus de messages…), chacun avec sa déclaration, ses erreurs et ses
  permissions. Aucun modèle commun.
- La console est du texte libre, sans schéma ni code d'erreur.
- Plusieurs centaines de commandes de l'éditeur n'existent que comme rappels d'interface.
  Un greffon contourne ce manque en simulant des frappes et des clics.
- Les canaux distants sont peu protégés par défaut, et les appels ne passent pas tous par
  les transactions.

La règle n°3 demande l'inverse sur chaque point : un seul modèle, typé, complet, couvrant
le runtime autant que l'éditeur, sûr par défaut.

## Points à trancher dans le design (pas ici)

Ce fichier fixe l'exigence, pas l'architecture. Le design de la spec `P1-coeur-du-moteur/007-commandes-et-pilotage/` devra trancher,
documentation à jour à l'appui :

- la forme de la déclaration d'une commande (macro dérivée, schéma généré) ;
- la version de la spécification UTCP visée et la forme du manuel publié ;
- le SDK MCP retenu et les transports (stdio, HTTP) ;
- la relation entre commandes, command buffers de l'ECS et transactions de l'éditeur ;
- le modèle de permissions et l'authentification distante ;
- les licences des dépendances ajoutées : seules celles de la liste blanche de `deny.toml`
  (ni GPL, ni LGPL, ni MPL, ni CDLA : DEC-061).

## Ajouts à la stack

Dépendances introduites par cette règle, à confirmer dans le design :

| Besoin | Piste | Remarque |
|--------|-------|----------|
| Serveur MCP | SDK Rust officiel du protocole | licence et version à vérifier |
| Manuel UTCP | spécification UTCP ; génération directe du manuel à partir du registre | la crate `rs-utcp` est écartée : elle tire une dépendance sous licence MPL-2.0, refusée par DEC-061 |
| Terminal | analyse d'arguments dérivée de la déclaration de commande | pas de seconde définition des arguments |
