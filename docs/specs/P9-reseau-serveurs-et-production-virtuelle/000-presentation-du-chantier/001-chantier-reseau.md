# P9 — Réseau

| | |
|---|---|
| **But** | Réplication de l'état de l'ECS, par intérêt et en delta, avec prédiction côté client et réconciliation. |
| **Spec d'entrée** | `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` ; à connaître : `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md`, `docs/specs/P6-monde-animation-audio-terrain-foules-film/372-monde-ouvert/003-monde-ouvert-sommaire-et-validation.md` |
| **Design à produire** | `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` |
| **Porte** | **STOP-design**. |
| **Dépend de** | P8b validé ; s'appuie sur P1 (ECS prévu pour la réplication), P5 (déterminisme), P6 (zones) |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `etude-p1-ecs.md` | `World::extract`, photo du monde, déterminisme entre architectures (T-ECS-5, T-ECS-6, T-ECS-8) |
| `etude-p1-socle-memoire.md` | option `deterministic` pour le rejeu et le réseau (T-CPU-13) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` | réplication des PNJ proches un par un, foule ambiante par graine, pertinence sur l'index de cases (T-IA-8) |
| `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` | retour en arrière limité aux îlots touchés, réplication des événements de destruction (T-PHY-6, T-PHY-13) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md` | réplication de la classe A d'état d'animation, foule par graine (T-ANI-14) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | regard et mains jamais répliqués sans accord explicite (T-XR-6 ; DEC-184) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | événements de présentation à clé stable, aucun effet du son sur l'état de jeu, module audio absent du serveur dédié (T-AUD-14) |
| `etude-monde-ouvert.md` | pertinence par clé de cellule, chargement daté, sauvegarde par écart côté serveur, « un serveur, des cellules » (T-MON-5, T-MON-15, T-MON-16 ; DEC-195, DEC-198) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/026-particules/002-etudes-etude-effets-visuels.md` | seuls les événements d'effet voyagent (type, temps daté, position, graine), jamais des particules ; aucune autorité des effets (T-EFX-27 ; DEC-202) |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` | commandes d'intention et événements d'autorité sont ceux du réseau, capacités et inventaire sans clés de prédiction (resimulation du moteur), sauvegarde côté serveur au même format (T-JEU-11, T-JEU-17, T-JEU-21 ; DEC-205, DEC-137) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-etudes-etude-export-web.md` | transport en interface, WebTransport d'abord, WebSocket en repli ; un navigateur est toujours client, jamais hôte (DEC-168) ; certificat par empreinte ; chemin 2 le réalise, chemin 1 : demande à Trillion3D (T-WEB-18, T-NON-66 ; DEC-215) |

## Multijoueur par défaut (DEC-136)

Une partie solo est une partie en réseau dont le réseau est éteint : un seul monde qui fait
foi. Quand un joueur héberge, ou pour tester le multijoueur en local, un serveur qui fait foi
et un client tournent dans le même processus, sans transport entre eux. La logique de jeu est la même
en solo, sur un serveur et chez un client ; un jeu qui ne choisit pas le module réseau ne
l'embarque pas, sans changer sa logique. P1 pose avant P9 le monde solo qui fait foi, le serveur et le client locaux, les
commandes datées du pas et attribuées à un joueur, la photo du monde par pas et le retour en
arrière, l'application d'un pas tout entière ou pas du tout, et le refus d'une écriture hors
de l'autorité. Ce chantier y branche le transport, la pertinence, la priorité, la compression
et la mesure, sans second mécanisme (D12). Le calcul identique sur toutes les machines reste
une option du projet.

## Design et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` | Transport, description de l'état répliqué depuis l'ECS, suivi des modifications, intérêt par zones, priorisation, compression delta, prédiction et réconciliation, synchronisation du temps, rollback en option | `t3dd_net`, `t3dd_replication` |

## Dans l'éditeur (DEC-063)

Le premier éditeur existe depuis P3b : ce chantier y livre son panneau. Ici : les connexions, ce qui est répliqué vers qui, les conditions de réseau simulées, les corrections de prédiction. Chaque design le décrit dans sa section « Dans l'éditeur », et chaque action du panneau est une commande (règle n°3).

## Défauts visés

| Défaut | Ce que P9 doit montrer |
|--------|------------------------|
| D12 | La réplication lit l'ECS tel qu'il a été conçu en P1 ; rien n'est greffé après coup. Un seul modèle de réplication, un seul modèle de prédiction. |
| D2 | Le travail du serveur par entité et par connexion est parallèle. |
| D16 | Une entité qui ne change pas ne coûte rien au serveur. |
| D4 | Aucune allocation par paquet ni par entité sur le chemin chaud. |
| D1 | L'état répliqué n'est pas décrit par une réflexion runtime. |

## Techniques

| Niveau | Technique |
|--------|-----------|
| SHOULD | T-NET-1 : transport QUIC ou UDP maison, compression delta, réplication par intérêt, prédiction et réconciliation ; rollback en option |

Le brief classe tout le réseau en SHOULD : le design dit ce qui entre dans la première
version et ce qui vient ensuite.

**Transport et licences (DEC-061).** `quinn` reste dans la stack avec ses options par
défaut coupées : l'une d'elles tire une dépendance sous CDLA-Permissive-2.0, refusée. Le
design choisit le runtime et la cryptographie parmi les options restantes, vérifie les
licences de toute la chaîne, ou retient un transport UDP à nous.

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Coût serveur par entité et par connexion | `bench/reseau-serveur` | chiffres publiés ; seuils proposés dans le design |
| Bande passante par client | `bench/reseau-serveur` | avec et sans compression delta |
| C-7 latence perçue avec prédiction | `bench/latence` | avec latence réseau simulée |
| C-1, C-2, C-6, C-8, C-9 | — | toujours mesurés |

Les mesures se font en local, sur la machine de référence, avec latence et perte
simulées.

Jouer entre plusieurs ordinateurs ne demande aucun serveur externe (DEC-168) : un joueur héberge sur sa machine (rôle `host`), les autres le rejoignent (rôle `join`) sur le réseau local, par découverte automatique ou par adresse, ou en connexion directe par internet. Le projet serveur P9b n'est requis que pour les serveurs dédiés. Ce chantier pose aussi le chargement daté d'un niveau, appliqué au même pas dans tous les mondes, qui sert à un joueur qui rejoint une partie en cours (DEC-169) ; P1 ne charge un niveau que dans une paire en pause.

Exemple : `examples/p9-reseau` — un serveur et deux clients sans fenêtre, lancés et
observés par commandes.

## Surface de commande minimale

- session : héberger, rejoindre, quitter ; lister les connexions ; découvrir les parties du réseau local ;
- réplication : lire ce qui est répliqué vers qui, les priorités, les zones d'intérêt ;
- conditions réseau : simuler latence, gigue, perte ;
- prédiction : lire les corrections appliquées, leur ampleur, leur fréquence ;
- mesure : bande passante, taille des paquets, coût serveur ;
- événements : connexion, déconnexion, correction, dépassement de budget.

## Points d'attention tirés de la spec

- Dans l'app de référence, le réseau est greffé sur le modèle objet : l'état répliqué est la liste des
  champs réfléchis ; rôles et propriété sont des champs de l'acteur.
- Trois systèmes de réplication coexistent, négociés à la connexion. Le plus récent est
  un greffon désactivé par défaut et tourne dans un canal de l'ancien.
- En réplication classique, pertinence, priorité, comparaison et sérialisation tournent
  sur le thread de jeu, pour chaque couple acteur et connexion.
- Du travail est refait quand rien ne change ; le mode à marquage explicite a moins gagné
  que prévu, de l'aveu du source.
- Quatre modèles de prédiction non unifiés. Dans le plus récent, les objets que le joueur
  ne contrôle pas sont prédits vers l'avant par défaut, et non interpolés.
- Le temps serveur est répliqué sans compensation de latence.
- Bien fait chez l'app de référence, donc barre à dépasser : la comparaison de propriétés partagée entre connexions.

Le rollback dépend du déterminisme de Jolt, à établir dans `docs/specs/P5-physique/027-physique/009-physique-sommaire-et-validation.md` (P5) et non dans
le source de l'app de référence.

## Promesses reçues de P1

- **`entity.search` par `net_id`** (`004-monde-entites-et-composants` 52.9, venu de `004-monde-entites-et-composants` 44.14) : P1 n'a pas d'identité réseau, la recherche d'entités par `net_id` s'écrit ici, dans la surface de commande de `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md`.

## Déroulé

1. Relire les specs ; lever les `[à vérifier]` décisifs.
2. Rédiger le design, relecture de conformité, **STOP-design**.
3. Après validation : implémenter par lots, mesurer.
4. `docs/specs/000-suivi/RAPPORT-P9.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Le design porte `Statut : VALIDÉ`.
- [ ] Le coût serveur et la bande passante sont publiés.
- [ ] L'exemple à un serveur et deux clients tourne sans fenêtre ; le rapport est déposé.
