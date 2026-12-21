# P7 — Code de jeu en Rust et application native

| | |
|---|---|
| **But** | Écrire un jeu entièrement en Rust avec le moteur, itérer vite grâce au rechargement à chaud, isoler le code de jeu quand il le faut, et produire l'application native du jeu par une seule commande. |
| **Spec d'entrée** | `script-et-code-de-jeu.md` ; à connaître : `modules-et-build.md` |
| **Designs à produire** | `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md`, `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md`, `mecaniques-de-jeu.md` (DEC-205) |
| **Porte** | **STOP-design** après chaque design. |
| **Dépend de** | P6e validé (qui suit P6d) ; s'appuie sur P0 (itération), P1 (ECS, réflexion, commandes) et P6e (points d'accroche du séquenceur) |

## Études d'entrée obligatoires (DEC-150)

Ces études de `docs/references/` sont **verrouillées** : leurs techniques retenues sont dans `docs/regles/03-techniques-de-pointe/00-sommaire.md` (section « Techniques retenues par le tour de recherche »), et un design de ce chantier qui les ignore est refusé par la relecture de conformité.

| Étude | Ce qu'elle impose à ce chantier |
|-------|--------------------------------|
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/008-etudes-etude-pnj-navigation.md` | points d'accroche de l'IA dans l'interface de code de jeu : ordres, source de répliques, objets intelligents ; P7 dépend de P6d |
| `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/002-etudes-etude-assets-streaming.md` | rechargement à chaud par poignées et permutation à la frontière d'image (T-IO-11) |
| `docs/specs/P5-physique/027-physique/002-etudes-etude-physique.md` | interface de code de jeu pour la physique : événements, requêtes en lots, commandes de corps (T-PHY-10) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/012-etudes-etude-usages-hors-jeu.md` | réalité augmentée sur téléphone : module `ar` par plateforme derrière une interface commune (T-XR-8 ; DEC-182) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/020-audio/002-etudes-etude-audio.md` | jouer par événement nommé, jamais par fichier (T-AUD-12) |
| `docs/specs/P6-monde-animation-audio-terrain-foules-film/016-interface-en-jeu/025-etudes-etude-interface-jeu.md` | liaisons typées de l'interface au code de jeu, sans script (T-UI-1) |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/002-etudes-etude-code-de-jeu.md` | chantier principal de l'étude : trois couches d'itération (données partout, code natif sur poste par correctif binaire avec bibliothèque dynamique en secours, mods en WebAssembly seulement), jeu livré statique sans rechargeur, dossier d'`unsafe` seulement après `prep-recharge-code`, noms stables et pas de migration de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` au rechargement, panique attrapée par système, couche d'intentions et accessibilité XAG 107, caméra à ressort amorti sans zone double, sauvegarde atomique en fond, capacités et événements sans clés de prédiction, dialogues et quêtes en données sans script, test par rejeu ; brevets lus par le conseil avant les designs ; troisième design `mecaniques-de-jeu.md` (T-JEU-1 à T-JEU-27, T-NON-42 à T-NON-51 ; DEC-203 à DEC-206) |
| `etude-editeur.md` | interface WebAssembly des extensions de l'éditeur alignée sur celle des mods (T-EDI-18 ; DEC-209, DEC-203) |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-etudes-etude-export-web.md` | les deux chemins : le jeu est un `.wasm` séparé chargeable à la demande, sans fil nécessaire, sous le profil web `panic = "abort"`, frontière d'API en descripteurs, mêmes interfaces de mods ; chemin 1 : liste des demandes à Trillion3D (chargeur de module, appels au moteur) (T-WEB-1 à T-WEB-4, T-WEB-11, T-WEB-21 ; DEC-212, DEC-215) |

## Ce que DEC-010 change

Le brief intitulait ce chantier « Script WASM + hot reload Rust » et prévoyait un graphe
visuel compilé vers WASM. Le mainteneur a tranché depuis :

- **aucun script visuel, aucun graphe de logique** ;
- **aucun C++** ;
- **tout projet s'écrit en Rust, y compris les jeux créés avec le moteur.**

Le chantier devient donc : l'API qu'un jeu en Rust utilise, la structure d'un projet de
jeu, le rechargement à chaud du code de jeu, et l'isolation. wasmtime reste disponible
pour une seule chose : exécuter du code de jeu **Rust** compilé vers WASM (DEC-016). Le
design tranche entre natif rechargé à chaud, WASM, ou les deux selon le contexte.

La spec n'est donc pas lue pour reproduire script visuel, mais pour inventorier les besoins
qu'il couvre et que l'approche tout-Rust doit couvrir autrement.

## Reçu de P0

Deux décisions du mainteneur à la porte de P0, que `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` porte :

- **Les chemins de fichiers sources du build livré (DEC-095).** L'exécutable `release` de
  P0 garde 68 chemins de fichiers sources, dont 3 sous le dossier personnel de qui l'a
  construit (`bench/resultats/P0/symboles-release-profiling.txt`) : DEC-067 n'est pas
  entièrement tenue. La commande de livraison remplace les préfixes de chemins, ou le
  profil prend l'option `trim-paths` de Cargo si elle est stable.
- **La sélection du niveau de CPU au lancement (DEC-096, T-BUILD-2).** P0 n'active que le
  plancher `apple-m1`. Piste de départ : sur Apple, un seul exécutable au plancher et des
  noyaux de calcul choisis à l'exécution ; sur x86-64, un exécutable par niveau et un
  lanceur (`bench/temps-de-build/README.md`, « Niveaux de CPU »).

## Designs et crates

| Design | Contenu | Crates |
|--------|---------|--------|
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | API de jeu, structure et gabarit d'un projet de jeu, rechargement à chaud du code Rust avec migration d'état, isolation du code de jeu, composition de données sans logique (prefabs), actions étalées dans le temps, débogage ; **reçu de `core.md` amendement [`027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/027-les-arrets-de-l-auteur-de-core-l7b-le-reste-de-la-facade.md) point 6** (report de `core-L7b`, 2026-12-04) : le rechargement des types d'un monde en marche, l'appel de `World::rekey` sur le monde principal puis de `ModuleHost::types_changed`, avant le lot qui suit, par la façade, et l'essai `a_rekeyed_world_gets_a_recipe_with_its_new_types` | `t3dd_game`, `t3dd_hot_reload`, `t3dd_wasm_host` |
| `mecaniques-de-jeu.md` | Mécaniques courantes fournies comme systèmes, sur le modèle de DEC-190 (le moteur fournit les systèmes, le jeu écrit les comportements, des exemples sont livrés éteints) : entrées et accessibilité, caméra, contrôleur de jeu, inventaire, sauvegarde, dialogues et quêtes, capacités et effets de jeu, événements ; test de jeu par rejeu. Modules **allumés par défaut** dans un nouveau projet : entrées, caméra de base, sauvegarde. Modules **éteints par défaut**, proposés par le moteur quand une scène en a besoin : inventaire, dialogues, quêtes, capacités. La sauvegarde et les entrées peuvent avoir leur propre design si elles grossissent. Les brevets relevés (rechargement à chaud, sauvegarde, caméra) sont lus par le conseil avant ces designs (DEC-206) | une crate par mécanique, noms `t3dd_` fixés par le design |
| `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` | Ce qu'est un jeu livré, la commande qui le produit (compiler, cuire les assets, préparer le cache de pipelines, retirer les symboles, assembler, signer), les cibles, le lancement, les réglages d'un jeu livré | `t3dd_bundle` |

## Construire et lancer un jeu (DEC-020, DEC-021)

**En quoi un jeu est compilé.** Un jeu est un projet Rust qui dépend des crates du
moteur. Le build compile le code du jeu et le moteur ensemble en **un seul exécutable
natif** : du code machine pour la plateforme visée, sans machine virtuelle ni
interpréteur. Les assets cuits l'accompagnent dans des fichiers de données.

| Plateforme | Ce qui est livré | État sur la machine de référence |
|------------|------------------|----------------------------------|
| macOS | une application (`.app`) : l'exécutable, les données, sa fiche d'identité, signée | construite et mesurée |
| Windows | un exécutable et ses données | conçue, non construite ici (DEC-047) |
| Linux | un exécutable et ses données | conçue, non construite ici (DEC-047) |
| Web | un jeu Trillion3D | chantier P8b |

**Le code livré n'est pas lisible (DEC-067).** Un jeu livré ne contient ni source, ni
script, ni code intermédiaire interprété : seulement du code machine. `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md`
établit ce que le build de livraison retire et garde :

| Élément | Dans un jeu livré |
|---------|-------------------|
| Symboles et informations de débogage | retirés de l'exécutable ; gardés à part par l'auteur, pour lire un rapport de crash |
| Noms de types et de champs issus de la réflexion | seulement ceux dont le jeu a besoin à l'exécution ; les métadonnées d'éditeur n'y sont pas (D5) |
| Noms et descriptions des commandes et des réglages | ceux que le jeu laisse ouverts au joueur ; le reste est fermé ou retiré |
| Chemins de la machine de build, messages de diagnostic | retirés ou neutralisés |
| Assets | cuits, dans leurs formats d'exécution ; les sources ne sont pas livrées |
| Modules du moteur | seulement ceux que le projet a choisis (DEC-101) : un module non choisi n'est ni compilé dans l'exécutable, ni livré avec ses données ; la taille du jeu avec et sans chaque module se publie (`bench/build-application`) |

Le design dit ce que cela change à la taille et au démarrage, et comment l'auteur
retrouve une pile lisible à partir d'un rapport de crash. Le moteur lui-même reste en
dépôt privé (DEC-044). Pour le web, la logique est livrée en WebAssembly : plus facile à
relire que du code machine, jamais le source.

**Le build passe par l'outillage Rust.** Une seule commande de notre outillage produit
l'application. Aucun projet d'un environnement de développement tiers, aucun système de
build externe à tenir à jour. Cette commande est une commande comme les autres : elle se
lance depuis le terminal, par MCP et par UTCP, rend sa progression, et s'annule.

**Le même jeu pour le web (DEC-041).** Pour l'export par Trillion3D (P8b), la logique de
jeu en Rust est compilée en WebAssembly, pas traduite. `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` conçoit donc
l'interface entre le jeu et le moteur pour qu'elle existe des deux côtés : la liste des
appels qu'un jeu fait au moteur, et ceux que le moteur fait au jeu à chaque image. Il
dit quelle part de cette interface est portable vers le web, et ce qui ne l'est pas.

Livrable de P7 (DEC-055) : `docs/references/demande-trillion3d-module-de-jeu.md`, la
description de ce qu'il faut ajouter à Trillion3D (chargeur de module WebAssembly, liste
des appels du jeu au moteur). Le mainteneur le réalise dans Trillion3D. Les appels du jeu
au moteur portent nos noms ; leur correspondance avec ceux de Trillion3D est tenue par
l'export (DEC-060).

**Frontière non Rust (DEC-042).** Charger du code à chaud impose `unsafe` : le design
demande une crate-frontière pour cela, ou choisit une voie qui s'en passe.

Ce que `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/025-jeu-livre-sommaire-et-validation.md` doit établir :

- les étapes du build, ce que chacune produit, et ce qui est réutilisé d'un build à
  l'autre (rien n'est refait si rien n'a changé) ;
- les profils : développement, livraison, profilage ;
- le niveau de CPU visé et la sélection au lancement (T-BUILD-2) ;
- ce qu'un jeu livré laisse régler au joueur, et ce qui reste réservé à l'auteur
  (règle n°4) ;
- ce qu'un jeu livré expose comme commandes (règle n°3), et comment cet accès se ferme ;
- le démarrage : du lancement à la première image, sans compilation de pipeline (C-3).
- Les langues d'un jeu livré (`presentation.md` amendement [`017-les-textes-que-le-systeme-dessine-pour-nous-parlent`](../../P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/amendements/017-les-textes-que-le-systeme-dessine-pour-nous-parlent.md), 17.14 D4) : la table des langues est une donnée du projet (codes, identifiants pour le système sous les formes Apple, Windows et gettext, noms, langue de repli), lue au lancement et donnée à l'hôte par `HostLaunch.host_offers` ; le paquet la déclare au système (`CFBundleLocalizations` et sa langue de développement ; `localeConfig` sous Android), sous Apple par la fonction de l'éditeur qui écrit la liste de propriétés (`src/app_facts.rs`), qui reçoit les identifiants et le repli en arguments et y passe telle quelle, sans copie, retirée de l'éditeur au même lot, que l'éditeur et son script de construction prennent ensuite de `t3dd_bundle` (le script par un `#[path]`, sans dépendance de construction, sa ligne `cargo::rerun-if-changed` suivant le fichier à son nouveau chemin) ; la langue de repli n'a qu'une source, le champ de la table, qu'aucun réglage ne double, pris au build pour le paquet et au lancement pour les mots ; un projet neuf part de l'anglais.

## Dans l'éditeur (DEC-063)

Le premier éditeur existe depuis P3b : ce chantier y livre son panneau. Ici : l'état du rechargement à chaud et ses erreurs, les systèmes de jeu et leurs réglages, la commande qui produit l'application et sa progression. Chaque design le décrit dans sa section « Dans l'éditeur », et chaque action du panneau est une commande (règle n°3).

## Défauts visés

| Défaut | Ce que P7 doit montrer |
|--------|------------------------|
| D9 | La logique de jeu est du Rust compilé, jamais interprété. |
| D10 | Une modification de code de jeu est visible en jeu sans redémarrage ; le délai est mesuré. |
| D11 | Une erreur dans le code de jeu n'emporte ni le moteur en développement ni, en P8, l'éditeur. |
| D5 | L'API de jeu repose sur la réflexion à la compilation de P1, sans génération de code séparée. |
| D2 | Le code de jeu tourne dans des systèmes parallèles, pas sur un thread unique. |

## Critères mesurés

| Critère | Banc | Remarque |
|---------|------|----------|
| Délai modification → effet en jeu | `bench/iteration-code-de-jeu` | chiffre publié ; seuil proposé dans le design. C-1 (< 5 s) en est le plancher. |
| C-1 build incrémental | outillage de P0 | sur une crate de jeu |
| Durée d'un build complet et d'un rebuild sans changement | `bench/build-application` | chiffres publiés |
| Taille de l'application et temps de démarrage | `bench/build-application` | du lancement à la première image ; chiffres publiés |
| C-1, C-2, C-3, C-6, C-8, C-9 | — | toujours mesurés, code de jeu chargé |

Exemple : `examples/p7-jeu` — un petit jeu écrit en Rust, modifié à chaud pendant qu'il
tourne. C'est aussi le gabarit de projet de jeu.

## Surface de commande minimale

- projet : créer un projet de jeu depuis le gabarit, le construire, le lancer ;
- application : produire l'application d'une cible, lire la progression, annuler, lister
  les cibles, lire le rapport du dernier build, lancer l'application produite ;
- rechargement : recharger le code de jeu, lire l'état du dernier rechargement, ses
  erreurs, la migration d'état effectuée ;
- systèmes de jeu : lister, activer, désactiver ;
- isolation : lire les limites appliquées au code isolé, les dépassements ;
- événements : rechargement réussi, rechargement refusé, erreur du code de jeu.

Les commandes d'un jeu sont déclarées par le jeu avec le même mécanisme que celles du
moteur : un jeu est lui aussi entièrement pilotable (règle n°3).

## Points d'attention tirés de la spec

Besoins que script visuel couvre dans l'app de référence et qu'il faut couvrir sans lui :

- **Composition sans logique.** Un script visuel sans graphe sert de prefab. Ce besoin est de
  la donnée, pas du code : il relève des assets et de l'ECS, pas d'un langage.
- **Actions étalées dans le temps** : délais, chronologies, attentes d'événement.
- **Itération sans recompiler le moteur**, accessible à quelqu'un qui n'est pas
  programmeur moteur.
- **Débogage de la logique** : points d'arrêt, inspection des valeurs.

Défauts constatés à ne pas reproduire :

- Les garde-fous contre les boucles infinies et la récursion n'existent qu'en
  développement : un build livré n'en a aucun.
- Aucune isolation : la logique de jeu peut lancer des commandes arbitraires.
- Tout s'exécute sur le thread de jeu.
- Un appel sur une référence absente est sauté en silence et rend zéro.
- Le changement de disposition d'un type pendant un rechargement est le cas dangereux
  (voir `modules-et-build.md`).

Question laissée au design par la décision tout-Rust : comment quelqu'un qui n'est pas
programmeur compose et règle du gameplay. La réponse passe par les données, l'éditeur et
les commandes, pas par un langage visuel.

## Demandé par le design de la fenêtre (`presentation.md` §13.6, DEC-251)

À `mecaniques-de-jeu.md` : créer le profil d'un joueur et le lier à lui (`setting.user.create` et le lien que `reglages.md` §3.4 confie « au module qui les crée ») ; d'ici là, la règle du joueur seul de `presentation.md` §3.10.

## Déroulé

1. Relire les deux specs ; lever les `[à vérifier]` décisifs.
2. Rédiger les trois designs, relecture de conformité, **STOP-design** pour chacun.
3. Après validation : implémenter par lots, mesurer.
4. `docs/specs/000-suivi/RAPPORT-P7.md`, puis **STOP-chantier**.

## Terminé quand

- [ ] Les trois designs portent `Statut : VALIDÉ`.
- [ ] Une commande produit l'application macOS du jeu d'exemple ; elle démarre ; durée, taille et démarrage sont publiés.
- [ ] L'exécutable livré ne contient ni symboles ni chemins de la machine de build, test à l'appui.
- [ ] La demande d'ajout à Trillion3D est rédigée et remise au mainteneur.
- [ ] L'exemple de jeu est modifié à chaud sans redémarrage ; le délai est publié.
- [ ] Un test montre qu'une erreur du code de jeu est contenue.
- [ ] Le dépôt ne contient ni C++ ni script visuel ; le rapport est déposé.

## Choix du mainteneur

- Les jeux créés avec le moteur vivent dans des dépôts séparés. Ce dépôt garde seulement de petits exemples (DEC-053).
