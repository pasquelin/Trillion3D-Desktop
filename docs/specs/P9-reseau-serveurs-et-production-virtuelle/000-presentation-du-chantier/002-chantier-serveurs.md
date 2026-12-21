# P9b — Serveur de simulation et protocole des services en ligne

| | |
|---|---|
| **But** | Extraire du jeu son serveur de simulation, le déployer sur autant de machines qu'il faut pour des millions de joueurs répartis en canaux de jeu, et écrire le protocole qui le relie aux services en ligne du projet Trillion3D Server. |
| **Entrée** | `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` (étude des techniques et des architectures, sur le web) ; à connaître : `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/001-etude-reference.md`, le design `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` de P9 |
| **Design à produire** | `serveurs.md` |
| **Porte** | **STOP-design**. |
| **Dépend de** | P9 validé ; s'appuie sur P1 (modules, commandes, réglages, monde, boucle de temps), P7 (programme livré, code de jeu) et P9 (transport, réplication) |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `etude-p1-ecs.md` | passage d'entités d'un monde à un autre pour les canaux (T-ECS-8) |
| `etude-p1-commandes-reglages-scene.md` | sécurité des outils d'agent : texte non fiable, approbation d'un outil nouveau (T-PIL-5) |
| `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` | plusieurs mondes par processus de serveur, mondes physiques en parallèle (T-PHY-5) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md` | classe A d'état d'animation sur le serveur sans fenêtre (T-ANI-14) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | ferme de calcul : travaux de rendu reprenables sur les serveurs (T-FILM-11 ; DEC-182) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | voix Opus et suppression de bruit, module `voice` éteint par défaut (T-AUD-17) |
| `etude-monde-ouvert.md` | zones de serveur = ensembles de cellules, migration par extraction ; brevets de partition lus avant le design (T-MON-17, T-NON-27 ; DEC-197) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | le serveur dédié ne contient aucun module d'effets (T-EFX-27 ; DEC-101) |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` | sauvegarde côté serveur dans le format commun du moteur, sans module de caméra ni d'entrées dans le serveur dédié (T-JEU-17, T-JEU-26 ; DEC-137, DEC-205) |

## Ce que le mainteneur a décidé (DEC-136, DEC-137)

- **Tout est multijoueur par défaut.** Une partie solo est une partie en réseau dont le
  réseau est éteint ; le serveur qui fait foi et le client tournent alors dans le même
  processus. La logique de jeu est la même en solo, sur un serveur et chez un client.
- **Deux projets.** Le serveur de simulation reste ici : c'est le moteur sans fenêtre, avec
  la même logique de jeu. Les services en ligne (canaux, matchmaking, présence, comptes,
  sauvegarde côté serveur, déploiement et orchestration) vivent dans un projet à part,
  **Trillion3D Server**, avec son dépôt, ses designs et ses lots. Ce chantier écrit le
  protocole commun et ses interfaces, qui relient les deux.
- **Le serveur s'extrait du jeu.** Le même code de jeu se construit en programme serveur sans
  fenêtre, sous Linux en premier, sans les modules d'image, de son ni d'interface (DEC-101).
- **Des canaux de jeu.** Un canal (partie, instance ou zone) est l'unité de montée en charge :
  il ne partage aucun état avec les autres. Un processus peut tenir plusieurs canaux ; les
  joueurs passent d'un canal à l'autre.
- **Une base générée, puis à soi** : côté Trillion3D Server, un module génère une base de
  services en Rust que le projet de jeu possède et modifie ; chaque service a une interface
  écrite et se remplace par un service du marché. Ce chantier en fixe le contrat côté
  moteur.
- **Échelle visée :** de l'ordre de 1 000 000 de joueurs simultanés, sur de nombreuses
  machines, jamais dans un seul processus. Exemples donnés par le mainteneur : un monde
  ouvert en ligne et un jeu de tir en ligne, sur PC et consoles.
- **Plateformes :** jeu croisé PC et consoles. Ce qui demande un kit de console (sous accord
  de confidentialité) s'écrit « conçu sans être mesuré ».

## Un seul serveur, trois tailles

Le même programme serveur et la même logique de jeu à toutes les tailles ; seule la
configuration change, jamais le code (aucun « si on est en test ») :

| Taille | Pour quoi | Ce qui tourne |
|--------|-----------|---------------|
| dans le jeu | jouer seul ; héberger quelques amis | le serveur de simulation dans le processus du jeu ; un ami s'y connecte, par un relais si besoin |
| test local | tester le multijoueur pendant le développement : une commande, ou un geste dans l'éditeur, lance un serveur et N joueurs sur la machine | le programme serveur et plusieurs clients ; les services de Trillion3D Server dans leur version « en mémoire », tout-en-un, sans base de données ni nuage |
| production | un gros jeu en ligne | les serveurs de simulation déployés, les services de Trillion3D Server répartis |

Chaque service a deux faces, « en mémoire » pour le test et « production » répartie, derrière
la même interface. Le test local simule le mauvais réseau (latence, pertes, coupures, réglables),
se remplit de joueurs factices qui jouent par commandes (DEC-132), enregistre et rejoue une
partie à l'identique, et recharge le code du serveur à chaud quand P7 le permet.

## Ce que le design doit établir

- le programme serveur : comment un projet le produit d'une commande, ce qu'il contient et
  ce qu'il laisse de côté, comment il démarre, s'arrête, se met à jour et se surveille ;
- le canal : ce qu'il tient, combien de joueurs, combien de canaux par processus et par
  machine, ce que coûte un joueur ; plusieurs mondes par processus, rien de global dans le
  moteur ;
- le passage d'un joueur d'un canal à l'autre, la reconnexion, l'arrivée en cours de partie,
  les spectateurs et les rejeux ;
- le protocole avec Trillion3D Server : annonce et état d'un canal, entrée et sortie des
  joueurs, jetons de connexion, sauvegarde, versions mêlées pendant une mise à jour ;
- la sécurité : rien ne fait confiance au client, limites par commande, jetons de connexion,
  protection contre les attaques par saturation ;
- l'identité des joueurs et le lien avec les comptes des plateformes, par des interfaces ;
- ce qu'il faut au moins comme infrastructure, et ce que le pair à pair permet ou non.

## Dans l'éditeur (DEC-063)

Lancer un serveur local et plusieurs clients, voir les canaux, les joueurs et la charge, simuler
la latence et les pertes. Chaque action est une commande (règle n°3).

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Joueurs par canal, canaux par processus, coût par joueur | `bench/serveurs-simulation` | en local, machine de référence |
| Passage d'un canal à l'autre | `bench/serveurs-simulation` | durée, perte d'état nulle |
| C-1, C-2, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p9b-serveurs` — plusieurs serveurs de simulation sans fenêtre, des clients
sans fenêtre, un service de canaux réduit au strict nécessaire pour l'essai, lancés et observés
par commandes.

## Déroulé

1. Lire l'étude ; lever les questions décisives auprès du mainteneur.
2. Rédiger `serveurs.md` avec `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` de P9, relecture de conformité, **STOP-design**.
3. Après validation : implémenter par lots, mesurer.
4. `docs/specs/000-suivi/RAPPORT-P9b.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] `serveurs.md` porte `Statut : VALIDÉ`.
- [ ] Une commande produit le programme serveur d'un projet ; il démarre sans fenêtre.
- [ ] L'exemple tourne : plusieurs serveurs, clients, passage d'un canal à l'autre.
- [ ] Le protocole avec Trillion3D Server est écrit et testé des deux côtés de l'exemple.
- [ ] Les chiffres par joueur et par canal sont publiés ; le rapport est déposé.
