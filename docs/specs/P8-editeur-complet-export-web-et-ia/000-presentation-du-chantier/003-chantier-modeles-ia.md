# P8c — Modèles d'IA de l'éditeur

| | |
|---|---|
| **But** | L'éditeur télécharge des modèles d'IA sur geste de la personne et les fait tourner en local, dans un processus séparé et sans réseau, sans jamais gêner la vue 3D. |
| **Entrée** | `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/005-etudes-etude-modeles-ia.md` : l'audit d'une application tierce qui fait déjà cela (catalogue, téléchargement, exécution). Aucune spec de l'app de référence. |
| **Design à produire** | `modeles-ia.md` |
| **Porte** | **STOP-design**. |
| **Dépend de** | P8 validé ; s'appuie sur P1 (commandes, réglages), P3b (panneau d'éditeur) et P6b (animation) |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` | accueillir la mise en œuvre de `pnj-langage` sur l'infrastructure de modèles (T-IA-9) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/002-etudes-etude-animation.md` | modèles d'animation appris (motion matching appris, diffusion, flux, voix vers visage) en modules éteints, sur des bases libres à usage commercial seulement (T-ANI-5, T-ANI-9, T-NON-17 ; DEC-178) |
| `etude-monde-ouvert.md` | l'IA générative du monde est un outil d'éditeur qui propose un relief, jamais un chemin livré (T-MON-20, T-NON-29 ; DEC-198) |
| `etude-editeur.md` | niveaux d'accès par classe d'effet, lecture seule par défaut, un pas d'annulation par appel d'agent, journal, texte non fiable, commandes de capture (T-EDI-20, T-EDI-21 ; DEC-210) |

## Ce que le mainteneur a décidé (DEC-135)

- Un **petit chantier à part**, après P8. C'est un **outil de l'éditeur seulement**, jamais
  dans le jeu livré : un jeu n'embarque ni poids ni code d'IA (DEC-101, DEC-113).
- **Les licences des poids sont l'affaire de la personne** qui les télécharge : « vu qu'on
  les télécharge, les licences ne sont pas liées à l'app, c'est aux utilisateurs de gérer ».
  Donc aucun poids n'est livré avec l'éditeur ni avec un jeu ; le catalogue montre, pour
  chaque modèle, la licence déclarée, sa source et ce qu'on sait de sa provenance ; la
  personne décide et télécharge elle-même. `deny.toml` (DEC-061) continue de juger les
  crates du dépôt, pas les poids.
- **Squelette et poids de peau automatiques** : un algorithme classique d'abord, rapide, sans
  téléchargement. Un modèle d'IA ne le remplace que s'il fait mieux à la mesure (DEC-130).
  Make-It-Animatable entre au catalogue (« remets Make-It-Animatable dans le catalogue ») :
  le catalogue montre sa licence déclarée et sa provenance (données Mixamo, dont Adobe
  interdit cet usage), et la personne décide. L'algorithme reste le défaut.
- **Exécution** : un banc de préparation choisit le moteur, comme pour la physique (DEC-134).
  Les modèles tournent toujours dans un processus séparé, sans réseau, qu'on arrête pour
  rendre la mémoire.
- Les usages se branchent ensuite : squelette, poids de peau et reciblage dans `docs/specs/P6-monde-animation-audio-terrain-foules-film/019-animation/009-animation-sommaire-et-validation.md`
  (P6b) ; assistant dans l'éditeur.

## Design et crates

| Design | Contenu | Crates (à décider au design) |
|--------|---------|------------------------------|
| `modeles-ia.md` | Catalogue épinglé, téléchargeur, stockage, exécution dans un processus séparé, verdict de la machine, commandes, réglages, panneau | `t3dd_ml_catalog`, `t3dd_ml_fetch`, `t3dd_ml_store`, `t3dd_ml_run` |

## Banc de préparation (DEC-135)

Avant le design, un banc met les moteurs candidats, en Rust ou branchés, sur les mêmes
modèles : par exemple candle, llama-cpp (en bibliothèque ou en programme enfant), un moteur
ONNX en Rust. Mêmes modèles : un petit modèle de langage de 1 à 2 milliards de paramètres,
un de 7 milliards, un petit modèle ONNX. Mesures : temps de chargement à froid, jetons par
seconde, pic de mémoire, rendue au déchargement, et **effet sur la fluidité d'une vue 3D qui
tourne en même temps** (temps d'image, DEC-103). Le plus rapide est pris au-delà du bruit
(DEC-130) ; les licences, versions et dépendances de chaque candidat sont relevées (DEC-102).
Une dépendance C++ passe par la règle de la stack (`04-stack-imposee.md`) ; un `unsafe` de
notre part demande le dossier de DEC-083 et DEC-086. Tout ce qui demande CUDA s'écrit « conçu
sans être mesuré » : seule la famille Apple est exécutable.

## Les pièces

| Pièce | Ce qu'elle fait |
|-------|-----------------|
| Catalogue | Données livrées avec l'éditeur, signées s'il devient un jour distant. Par modèle : usage, format, moteur, licence déclarée et source, provenance connue, fichiers (adresse épinglée à une version, octets, SHA-256), disque, mémoire annoncée. Un outil en Rust le fabrique à partir de la source, rien n'est tapé à la main. |
| Téléchargeur | Fichier provisoire, reprise après coupure, empreinte vérifiée au fil du flux, renommage atomique, annulation, progression, plafond de débit. **Refusé avant de commencer** si cela ne tient pas sur le disque (le provisoire compte). Jamais sans geste de la personne ; confirmation au-delà d'un seuil réglable. Réseau coupé : état « en attente ». |
| Format | Liste blanche stricte de formats sans code exécutable (GGUF, safetensors) ; jamais de pickle ouvert en exécutant son code ni de code Python (les poids d'un modèle livré en pickle, comme Make-It-Animatable, passent par un lecteur restreint qui n'en garde que les tenseurs et les convertit une fois en safetensors au téléchargement) ; aucun fichier de code ou bibliothèque native à côté des poids ; analyse bornée de l'en-tête. |
| Stockage | Dossier réglable ; liste de ce qui occupe l'espace ; suppression en un geste avec l'espace rendu affiché ; vérification complète sur demande ; fichiers provisoires abandonnés purgés après un délai réglable (DEC-131). |
| Verdict de la machine | Pour chaque modèle : tient, lent, pas assez de mémoire, pas assez de disque, matériel absent. Mémoire lue sur la machine, un seul pot sur Apple Silicon (DEC-105). |
| Exécution | Processus enfant sans réseau (preuve par le graphe des crates), mémoire et durée plafonnées, priorité basse, chargement paresseux, déchargement à l'inactivité, libération du moins récemment utilisé, arrêt du processus pour rendre la mémoire. |
| Usages | Squelette et poids de peau (l'algorithme d'abord, en P6b) ; reciblage par algorithme, un petit modèle pouvant proposer la table de correspondance des os ; assistant LLM local qui pilote l'éditeur par commandes (DEC-132) ; le reste plus tard. |

## Surface de commande minimale

Une action, une commande (PIL-1), découvrable par MCP, UTCP et terminal :

- lister les modèles, lire la fiche d'un modèle, lire le verdict de la machine ;
- télécharger, annuler, mettre en pause, vérifier ;
- supprimer (destructive : essai à blanc, et confirmation d'une personne si c'est une IA qui
  le demande) ;
- charger, décharger ;
- lire l'état : modèles installés, disque et mémoire occupés, téléchargements en cours ;
- par usage : proposer un squelette, converser (commandes ajoutées avec chaque usage).

Les réglages sont tous déclarés avec un défaut (règle n°4) : dossier des modèles, budget de
disque, téléchargements permis ou non (le mode sans réseau), plafond de débit, délai de
déchargement, threads d'inférence, part de mémoire allouable (ces trois derniers en `auto`),
adresse du catalogue, délai de purge, seuil de confirmation.

## Dans l'éditeur (DEC-063)

Ce chantier livre son panneau « Modèles d'IA » : liste filtrée par usage, taille, licence et
verdict de la machine ; progression ; installer, supprimer ; espace utilisé ; pour chaque
modèle, la licence déclarée, sa source et sa provenance, bien en vue avant le téléchargement.
Le design le décrit dans sa section « Dans l'éditeur », et chaque action du panneau est une
commande (règle n°3).

## Défauts visés

| Défaut | Ce que P8c doit montrer |
|--------|-------------------------|
| D13 | Téléchargement, empreinte, chargement et inférence ne bloquent ni l'éditeur ni la vue 3D ; tout est annulable. |
| D10 | Rien n'est recalculé ni retéléchargé quand rien ne change : un fichier déjà complet est sauté. |
| D11 | Une coupure ou un disque plein laisse le dépôt de modèles sain ; le provisoire reprend. |
| D4 | Aucune allocation par jeton dans le chemin chaud côté éditeur. |

## Critères mesurés

| Critère | Mesure | Remarque |
|---------|--------|----------|
| Banc de préparation du moteur d'inférence | chargement à froid, jetons par seconde, pic de mémoire | chiffres publiés, par candidat |
| Effet sur la vue 3D | temps d'image de la vue avec et sans inférence | doit rester dans le bruit (DEC-103) ; la vue n'est pas gênée |
| Mémoire rendue | part rendue après l'arrêt du processus | chiffre publié |
| Téléchargement | reprise après coupure ; refus avant de commencer sur disque trop petit | tests dédiés |
| C-1, C-8, C-9 | — | toujours mesurés |

Exemple : `examples/p8c-modeles-ia`, par commandes — lister, télécharger un petit modèle,
le charger, l'interroger, le décharger, le supprimer.

## Risques

| Risque | Réponse |
|--------|---------|
| Taille des modèles, disque limité (DEC-131) | Refus avant de commencer, budget réglable, suppression en un geste, jamais de téléchargement automatique. |
| Licence ou provenance d'un poids | Le catalogue la montre sans rien cacher ; la personne décide (DEC-135). Rien n'est livré. |
| Fichier téléchargé non fiable | Formats sans code exécutable seulement ; empreinte épinglée ; processus sans réseau, plafonné. Un défaut dans l'analyseur d'un moteur reste possible : le dire. |
| Fluidité de la vue 3D (même mémoire, même GPU) | Tâche déclenchée par la personne, priorité basse, admission mémoire, banc d'impact. |
| Réseau et sources indisponibles | Reprise, état « en attente », adresse de repli réglable, certificats du système. |
| Dépendances (licence, taille, C++) | `cargo deny` à chaque ajout ; relevé des licences au design (DEC-102). |
| Qualité du résultat d'un modèle | Un résultat est relu et annulable, jamais appliqué sans geste. |

## Déroulé

1. Relire l'audit ; relever les licences, versions et dépendances des moteurs candidats.
2. Banc de préparation, puis rédiger le design, avec le banc et ses chiffres ; relecture de
   conformité ; **STOP-design**.
3. Après validation : implémenter par lots, mesurer.
4. `docs/specs/000-suivi/RAPPORT-P8c.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Le design porte `Statut : VALIDÉ`.
- [ ] Le banc de préparation est publié et le moteur choisi à la mesure.
- [ ] Un petit modèle se télécharge, se charge, répond et se décharge, par commandes seulement.
- [ ] La vue 3D reste dans le bruit pendant une inférence.
- [ ] Aucun poids ni code d'IA dans un jeu livré.
- [ ] Le rapport est déposé.
