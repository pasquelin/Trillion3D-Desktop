# Spec — Export web : un jeu du moteur jouable dans un navigateur, par Trillion3D d'abord, par notre moteur en WebGPU ensuite, rien perdu en silence

| | |
|---|---|
| **Chantier** | P8 (P8b, export web) |
| **Date** | 2026-12-19 |
| **Specs d'entrée** | `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/001-etude-reference.md` (Unreal, courte) ; `002-etude-recherche-export-web.md` (2026-12-19) ; études de la spec 023 : `docs/specs/P7-code-de-jeu/023-jeu-livre-au-joueur/002-…` à `004-…` (export web, 2026-11-18) et `015-…` à `021-…` (Trillion3D, lu le 2026-11-16, complété le 2026-12-05) ; brief `docs/specs/P8-editeur-complet-export-web-et-ia/000-presentation-du-chantier/002-chantier-export-web.md` ; règle `docs/regles/11-trillion3d.md` |
| **Crates concernées** | `t3dd_export_web` (existe, vide ; chemin 1 et partie commune) ; `t3dd_export_webgpu` (neuve ; chemin 2) ; `t3dd_web_host` (neuve ; programme hôte de la page, compilé en WebAssembly) ; lignes partagées listées au §14.3 de la partie `007` |
| **Specs dont celle-ci dépend** | validés : `023` jeu livré (`project.bundle.run`, cible `web`) ; `018` registre et cuisson (profil `web`, `cook.output.get`) ; `017` chargement en continu ; `369` niveaux de rendu (départ web « moyen » au plus) ; `370` lumière indirecte (table d'export) ; `028` réseau (`t3dd_net_wire`, `t3dd_net_browser`) ; `029` code de jeu (module de jeu, mods) ; `016` interface en jeu ; `010` carte graphique (§3.24, contrat WebGPU) ; `013` shaders (cible WGSL) ; `011` présentation ; P1 : socle (`core`), boucle d'image (`frame`), ordonnanceur, commandes, réglages (`163`), scènes, ECS, espace de travail |

Sources de cette spec, lues le 2026-12-19 : les études ci-dessus ; les décisions DEC-020, DEC-025,
DEC-032, DEC-041, DEC-055, DEC-057, DEC-060, DEC-063, DEC-067, DEC-071, DEC-077, DEC-116, DEC-122,
DEC-142, DEC-148, DEC-203, DEC-211 à DEC-215, DEC-233, DEC-256, DEC-264, DEC-296, DEC-313, DEC-323,
DEC-343, DEC-353, DEC-355, DEC-360, DEC-361, DEC-362, DEC-363, DEC-366 (texte complet de
les specs) ; les tables « Export web » de toutes les specs validées
qui en ont une ; les engagements écrits pour « P8b » ou « `docs/specs/P8-editeur-complet-export-web-et-ia/374-export-web/003-export-web-sommaire-et-validation.md` » dans les specs de P1 à P9
(partie `004`, §2.8). Trillion3D a été relu en lecture seule le 2026-12-19 pour trois faits : version du
document de niveau (6), version des formats du moteur (13), absence de chargeur de logique en
WebAssembly. « Unreal » nomme l'app de référence, le concurrent à battre, jamais un modèle (DEC-323).

## Parties du document

Le texte de cette spec est rangé en parties. Cet index garde le titre, la table, les sections tenues par
les contrôles (§7, §8, §9, « Dans l'éditeur », §11, §16, Statut) et, pour chaque section déplacée, son
titre avec le lien vers sa partie.

| Partie | Contenu |
|---|---|
| [004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) | 2. Exigences EX-1 à EX-27 de l'étude de Trillion3D, R1 à R10 de l'étude d'export, questions Q-1 à Q-21 et leurs réponses, décisions reprises, engagements reçus des autres specs, existant réutilisé, qui possède quoi, face à Unreal, brevets, défauts locaux `EW-F1` à `EW-F12` |
| [005-architecture-commune-et-chemin-1.md](005-architecture-commune-et-chemin-1.md) | 3.1 à 3.20 : vue d'ensemble, les deux chemins, déclarations de sortie web des modules, plan et vérification, rapport, conversion du document de scène, assets par le compilateur de Trillion3D, matières, lumières, physique, interface, son, monde et flux, module de jeu en WebAssembly et pont, table de correspondance, cadence, maths, graines et horloges, sauvegarde, demandes à Trillion3D, hébergement, reproductibilité |
| [006-architecture-chemin-2-moteur-dans-le-navigateur.md](006-architecture-chemin-2-moteur-dans-le-navigateur.md) | 3.21 à 3.41 : programme hôte, deux binaires et isolation, fils, SIMD, mémoire, démarrage et cache de code, WebGPU par capacités, shaders, textures, stockage, chargement par HTTP, son et vidéo, entrées, réseau, interface et accessibilité, mods, cadence et boucle, panique, ce qui reste bloqué, premier geste du joueur |
| [007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) | 4. API publique et codes d'erreur ; 5. Modèle d'exécution ; 6. Mémoire ; 9. Surface de commande, événements, réglages ; 10. Stack ; 12. Tests et bancs ; 13. Écarts, risques, demandes, questions ; 14. Lots |

## 1. Objectifs et non-objectifs

**Ce que cette spec fait.** Un projet du moteur devient un **dossier statique jouable dans un
navigateur**, par une commande. Il fixe :

1. **deux chemins** (DEC-215) : le chemin 1, principal, convertit le projet vers Trillion3D et compile
   la seule logique de jeu en WebAssembly (DEC-041) ; le chemin 2, ensuite, fait tourner notre moteur
   entier dans le navigateur avec WebGPU ;
2. une **déclaration de sortie web** par module : chaque fonction dit, en données, si elle est gardée,
   réduite ou perdue, dans chaque chemin, et pourquoi ; un module sans déclaration bloque l'export ;
3. une **vérification sans écriture** (`project.web.check`) : ce qui sera gardé, réduit ou perdu, par
   fonction et par navigateur, **avant** tout export (T3D-8) ;
4. un **rapport d'export** : une ligne par perte ou réduction, avec code, objet et cause ; aucune perte
   silencieuse ;
5. la **conversion** du chemin 1 : document de scène vers document de niveau de Trillion3D, assets par
   son compilateur lancé comme programme séparé (DEC-077), matières, lumières, physique, interface,
   son, monde, par une **table de correspondance** tenue par l'export (T3D-7) ;
6. le **module de jeu** : notre logique Rust compilée pour `wasm32-unknown-unknown`, appelée par un pont
   de données en mémoire partagée, sans un appel par objet ;
7. la **liste des demandes à Trillion3D** (T3D-12, DEC-055), écrite par l'export, réalisée par le
   mainteneur ;
8. au chemin 2 : **deux binaires** (fils et SIMD si la page est isolée, un fil sinon, DEC-211), WebGPU par
   variantes de capacités, shaders Slang vers WGSL hors ligne, textures universelles (DEC-214), cache
   adressé par contenu, son par `AudioWorklet`, stockage OPFS ;
9. un **export reproductible** : mêmes entrées et mêmes options donnent les mêmes octets ;
10. un **réexport incrémental** : seul ce qui a changé se reconvertit (D10) ;
11. un **serveur de développement** qui sert les bons en-têtes, et l'ouverture du jeu dans un navigateur
    garanti (DEC-213).

**Ce qu'il ne fait pas.**

| Sujet | Où |
|---|---|
| La commande de production d'un jeu, le choix de la cible, la signature | `023` (jeu livré) : `project.bundle.run` cible `web` appelle `project.web.run` et rend son plan |
| La cuisson des assets et le profil `web` des cuiseurs | `018` ; cette spec appelle `cook.release` avec le profil `web` et lit `cook.output.get` |
| Le choix des niveaux de rendu et leur plafond web | `369` (`render.levels.web_start_max`, défaut `moyen`) |
| La correspondance de chaque terme de lumière indirecte | `370`, table « Export web » ; cette spec la charge, il ne la refait pas |
| Le format du fil réseau, le client du navigateur | `028` (`t3dd_net_wire`, `t3dd_net_browser`) |
| L'hôte des mods et leur interface | `029` ; cette spec fixe seulement comment le navigateur les exécute |
| La réalisation WebGPU de la couche d'accès à la carte | cette spec (chemin 2), sur le contrat de `010` §3.24 |
| Diffuser l'image d'un jeu natif vers un navigateur | hors de P8 (DEC-214) ; question rouverte avec P9 |
| L'éditeur dans un navigateur | non prévu (DEC-210) |
| Toute modification de Trillion3D | interdit (T3D-12) ; cette spec écrit des demandes |

**En quoi ce système fait mieux que l'app de référence et que les moteurs web.**

| Ce que le système fait mieux | Par rapport à quel constat | Mesure qui le montrera |
|---|---|---|
| Un jeu du moteur se joue dans un navigateur, sans serveur de jeu ; Unreal 5 n'a aucune cible web | `EW-F1`, `EW-F5` | essai `example_game_starts_in_a_browser` ; `bench/web-premier-ecran` |
| Aucun coût de serveur par joueur ; Unreal paie une instance et un encodeur par joueur | `EW-F2` | rapport : coût de serveur = fichiers statiques ; aucune machine à GPU |
| Le geste du joueur ne traverse pas le réseau ; Unreal paie un aller-retour à chaque geste | `EW-F3` | `bench/web-latence` : de l'entrée à l'image, dans le navigateur, contre la latence publiée de la diffusion d'image (non mesurée chez nous) |
| L'image est rendue sur place, sans compression vidéo ; Unreal montre une vidéo à débit borné | `EW-F4` (C-11) | `bench/web-fidelite` : FLIP contre l'image native de la même scène |
| Le joueur sait avant l'export ce qui est perdu, par navigateur ; aucun moteur web lu ne le dit | `EW-F7` | essais `check_lists_every_loss_before_export`, `no_silent_loss` ; part des fonctions gardées publiée |
| Fils et SIMD quand la page le permet, un fil sinon ; Godot est à un fil par défaut, Bevy sans fils au web ; Unity 6 a des fils au web pour son code C++ et Burst, jamais pour le code C# du jeu | `002` §2 | `bench/web-fils` : temps de simulation d'une scène fixe, 1 à 8 Workers, par navigateur |
| Face aux meilleurs moteurs web, sur une même scène : premier écran plus tôt, plus d'images par seconde, moins d'octets, moins de mémoire | `002` §2 | `bench/web-face-aux-moteurs` : Unity 6 web, PlayCanvas, Bevy ; gain visé au §12.3 de `007` |
| Premier écran tôt, et rapide au second lancement | `002` §1.2 | `bench/web-premier-ecran` : froid et chaud, octets avant la première image |
| Un réexport ne refait que ce qui a changé | D10 | `bench/web-reexport` : durée d'un export complet et d'un réexport après une retouche |

C-11 (une image plus belle) : face à Unreal, l'image n'est plus une vidéo. Face aux moteurs web, le
chemin 2 garde le rendu piloté par le GPU de notre moteur, borné par le niveau `moyen` au départ (369).

## 2. Exigences reprises des specs

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) : EX-1 à EX-27, R1 à R10,
Q-1 à Q-21, décisions, engagements reçus, existant, propriété, face à Unreal, brevets, `EW-F1` à
`EW-F12`.

### 2.6 Ce qui existe déjà et que cette spec réutilise

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.6)

### 2.7 Qui possède quoi

[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.7)

## 3. Architecture

### 3.1 à 3.20 Partie commune et chemin 1 (par Trillion3D)

[005-architecture-commune-et-chemin-1.md](005-architecture-commune-et-chemin-1.md)

### 3.21 à 3.41 Chemin 2 (notre moteur dans le navigateur)

[006-architecture-chemin-2-moteur-dans-le-navigateur.md](006-architecture-chemin-2-moteur-dans-le-navigateur.md)

## 4. API publique

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) (§4, §4.1)

## 5. Modèle d'exécution

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) (§5)

## 6. Mémoire

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) (§6)

## 7. Défauts évités

| # | S'applique ? | Réponse de la spec | Vérification |
|---|:---:|---|---|
| D1 | oui | Le jeu exporté garde l'ECS et ses poignées générationnelles ; le pont du chemin 1 échange des poignées et des tableaux plats, jamais des objets ; aucun `Rc` ni `Arc` dans les données du jeu | revue ; `bridge_exchanges_handles_only` |
| D2 | oui | Chemin 2 : l'ordonnanceur tourne sur une réserve de Workers quand la page est isolée, sur zéro fil sinon, en tranches ; chemin 1 : le module de jeu tourne dans un Worker, hors du fil principal ; l'export lui-même travaille en tâches de service parallèles | `bench/web-fils` ; `export_steps_run_in_parallel` |
| D3 | oui | Chemin 2 : simulation N+1, préparation N et carte N−1 gardées ; le fil principal ne fait que relayer la présentation ; chemin 1 : le module avance ses pas pendant que Trillion3D rend l'image précédente | `bench/web-fils` ; `main_thread_only_relays` |
| D4 | oui | Le pont du chemin 1 écrit dans deux files circulaires réservées au démarrage ; l'hôte du chemin 2 réutilise ses arènes, car la mémoire WebAssembly ne rend rien ; aucune allocation par image | **C-2** : `bridge_step_allocates_nothing`, `web_host_frame_allocates_nothing` |
| D5 | oui | Les déclarations de sortie web sont des attributs lus à la compilation ; la table de correspondance est générée des déclarations, jamais d'un texte analysé à l'exécution | `undeclared_module_blocks_export` ; `mapping_is_generated` |
| D6 | oui | Chemin 2 : tous les pipelines WGSL se créent au chargement, en asynchrone, avant la première image jouable ; aucune création en jeu ; chemin 1 : aucun shader du projet ne part, un shader sur mesure est dit perdu | **C-3** : `web_play_compiles_no_pipeline` |
| D7 | oui | Chemin 2 : rendu piloté par le GPU, dessin indirect (niveau 1, T-GPU-11), peu de commandes d'API, ce qui pèse plus au web qu'en natif ; chemin 1 : le rendu est celui de Trillion3D | `bench/web-commandes` |
| D8 | oui | Chemin 2 : le graphe de rendu place les barrières ; une seule file au web, le graphe l'accepte (`010` §3.24) | essai de `012` sur le profil simulé WebGPU |
| D9 | oui | Logique de jeu en Rust compilé en WebAssembly (DEC-041), jamais traduite en TypeScript ; aucun script visuel | `game_logic_is_compiled_wasm` |
| D10 | oui | Export adressé par contenu : un réexport ne refait que les étapes dont l'empreinte change ; le serveur de développement recharge la page à la fin d'un réexport | `bench/web-reexport` ; `reexport_skips_unchanged_steps` |
| D11 | oui | L'export tourne dans un processus de service ; un échec laisse le projet intact et la sortie précédente en place (écriture dans un dossier neuf, bascule par renommage) | `failed_export_leaves_project_and_output_intact` |
| D12 | oui | Positions `f64` du monde ramenées au repère de la caméra avant l'envoi au rendu ; chemin 1 : l'export découpe un monde trop grand en origines locales que Trillion3D lit, ou le dit ; réseau du navigateur en client seul (028) | `large_world_keeps_precision_on_export` |
| D13 | oui | L'export ne bloque pas l'éditeur : il est annulable et rend sa progression ; dans le navigateur, chargement en flux, rien ne bloque le fil principal | `export_is_cancellable_and_reports_progress` ; `bench/web-premier-ecran` |
| D14 | oui | Trois crates sans générique publique ; l'outil de nuit (DEC-212) est isolé dans l'outil d'export, le reste du dépôt en stable | C-1 ; `dev.crate_graph.check` |
| D15 | oui | Entrées lues juste avant la simulation ; aucun tampon de plus que le navigateur n'impose ; le navigateur cadence, l'heure d'affichage n'est pas demandée | `bench/web-latence` |
| D16 | oui | Rien ne change : le jeu exporté dort comme en natif (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`) ; onglet caché, la boucle s'arrête ; un réexport sans changement ne fait rien | **C-5** : `idle_web_game_costs_nothing`, `unchanged_reexport_does_nothing` |

Défauts locaux relevés : `EW-F1` à `EW-F12`, chacun avec sa réponse et sa vérification, en
[004-exigences-reponses-et-existant.md](004-exigences-reponses-et-existant.md) (§2.10).

## 8. Techniques appliquées

| Technique | Niveau | Appliquée ici ? | Comment | Statut sur la machine de mesure |
|-----------|:---:|:---:|---------|------------------------------------|
| `T-WEB-1` contrôle de `wasm32-unknown-unknown` par analyse statique | MUST | oui | l'étape `web-target` existe (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md` §15.18) ; cette spec y ajoute les crates du module de jeu et de l'hôte (§3.13, §3.21) | `web_target_rejects_std_fs_thread_clock` |
| `T-WEB-2` profil web à part, `panic = "abort"` | MUST | oui | §3.38 | conçu |
| `T-WEB-3` fil fourni ; zéro fil ou réserve de Workers | MUST | oui | §3.26 ; chemin 1 §3.13 | conçu ; `bench/web-fils` |
| `T-WEB-4` boucle appelée par l'hôte | MUST | oui | §3.37 ; chemin 1 §3.13 | conçu |
| `T-WEB-5` stockage asynchrone | MUST | oui | `WebStorage` §3.33 (lot de cette spec) ; chemin 1 : celui de Trillion3D (§3.17) | conçu |
| `T-WEB-6` budget de mémoire par classe d'appareil, arènes réutilisées, 4 Gio au plus | MUST | oui | §3.28 | `bench/web-memoire` |
| `T-WEB-7` rien ne bloque le fil principal | MUST | oui | §3.26 | `no_wait_on_main_thread` |
| `T-WEB-8` deux binaires | MUST | oui | §3.26 ; chemin 1 : le module de jeu aussi (§3.13) | `bench/web-fils` |
| `T-WEB-9` serveur de développement et en-têtes | MUST | oui | §3.19 | `dev_server_serves_isolation_headers` |
| `T-WEB-10` cargo, `wasm-bindgen`, `wasm-opt` ; compilateur de nuit isolé | MUST | oui | §3.21 | `nightly_is_confined_to_export_tool` |
| `T-WEB-11` démarrage tôt, modules à la demande, cache de code | SHOULD | oui | §3.29 | `bench/web-premier-ecran` |
| `T-WEB-12` WebGPU seul, variantes par capacité | MUST | oui | §3.30 sur le contrat de `010` §3.24 | conçu ; `bench/web-capacites` |
| `T-WEB-13` Slang vers WGSL hors ligne, deux validateurs | MUST | oui | §3.31 | conçu |
| `T-WEB-14` peu de commandes d'API | SHOULD | oui | §3.30 | `bench/web-commandes` |
| `T-WEB-15` textures universelles par défaut | MUST | oui | §3.32 | conçu ; `bench/web-textures` |
| `T-WEB-16` cache d'assets reconstruisible dans OPFS | SHOULD | oui | §3.33 | conçu |
| `T-WEB-17` son sur `AudioWorklet`, manette par interrogation | SHOULD | oui | §3.35, §3.36 | `bench/web-son` |
| `T-WEB-18` transport en interface | MUST | par `028` | §3.36 | voir `028` |
| `T-WEB-19` rapport d'export honnête, par navigateur | MUST | oui | §3.4, §3.5 | `no_silent_loss` |
| `T-WEB-20` navigateurs garantis | MUST | oui | §3.19 ; essais par navigateur (§12) | conçu ; Safari et Chrome sur la machine de mesure |
| `T-WEB-21` liste des demandes à Trillion3D | MUST | oui | §3.18 | conçu |
| `T-UI-12` interface en éléments de page avec ARIA (chemin 1) | MUST | oui | §3.10 | conçu |
| `T-AUD-3` `AudioWorklet`, bloc de 128 | MUST | oui | §3.35 | conçu ; `bench/web-son` |
| `T-IO-7` format universel pour le web seulement | MUST | oui | §3.32 | conçu |

### État de l'art

| Technique récente | Source et date | Gain attendu ici (images par seconde, qualité d'image) | Retenue ? | Mesure qui le justifie ou banc qui le montrera |
|-------------------|----------------|----------------------------------------------------------|:---:|---------------------------------------------------|
| Isolation par COOP `same-origin` et COEP `require-corp`, avec `Cross-Origin-Resource-Policy` sur chaque fichier servi | tous les navigateurs garantis ; Safari ne prend ni `credentialless` ni Document-Isolation-Policy (MDN, décembre 2026, `002` R24) | fils et mémoire partagée sous Safari aussi | oui, par défaut (§3.26) | essai `safari_is_isolated` ; `bench/web-fils` |
| Document-Isolation-Policy : isolation par un seul en-tête, par cadre | Chrome 137 (bureau), Chrome Android 146 ; ni Firefox ni Safari (`002` R3, R24) | fils pour un jeu posé dans un cadre d'un site de jeux, sous Chrome et Edge ; sous Safari et Firefox, un jeu dans un cadre reste sans fils, et le rapport le dit | oui, en plus (§3.26) | essai `isolation_by_either_header` |
| WebAssembly 3.0 : exceptions `exnref`, appels terminaux | W3C, septembre 2025 (`002` R2) | aucun gain d'image ; utile au code de jeu natif plus tard | non pour la panique (`abort`, §3.38) ; appels terminaux laissés au compilateur | — |
| Mémoire 64 bits | Chrome 133, Firefox 134, Safari 27.3 (`002` R24) | plus de 4 Gio ; coût de vitesse de 10 à 100 % mesuré par SpiderMonkey | non, pour son coût seul (§3.28) | `bench/web-memoire` (partie « 64 bits ») |
| SIMD relâché | Chrome 114, Firefox 146, Safari 27.3 (`002` R24) | calcul vectoriel plus rapide hors du calcul identique | oui, en variante, hors de `math.deterministic` (§3.27) | `bench/web-fils` (variante avec et sans) |
| JSPI | Chrome 137, Firefox 153, Safari 27 (`002` R24) | chargement plus simple ; aucun gain d'image | oui, en option du chargement seul, repli par messages (§3.33) | `jspi_absent_falls_back` |
| Cache du code compilé par adresse stable | V8 (`002` R6) | second lancement sans recompilation optimisante (jusqu'à une minute évitée sur un gros module) | oui (§3.29) | `bench/web-premier-ecran` (chaud) |
| Mode de compatibilité WebGPU (OpenGL ES 3.1) | Chrome 146, 2026-02-25 (`002` R11) | vieux Android jouables | palier mesuré, jamais par défaut (DEC-214) | `bench/web-capacites` |
| Sous-groupes WebGPU | Chrome 134 (`002` R10) | réductions plus rapides dans le rendu piloté par le GPU | oui, en variante (§3.30) | `bench/web-capacites` |
| Basis UASTC HDR | Basis Universal 2.x (`002` R17) | ciels et émissions HDR compressés au web, sans RGBA16F | oui (§3.32) | `bench/web-textures` |
| Encodage BC7 et ASTC sur le GPU au chargement | Ludicon Spark, 2025 (`002` R16) | fichiers plus petits sur le réseau à qualité égale | à mesurer : voie à nous seulement ; Spark refusé (licence) | `bench/web-textures` |
| Transport par dictionnaire pour un correctif | RFC 9842, septembre 2025 ; Chrome 130, Firefox 161 ; Safari non (`002` R12, R24) | correctif de jeu bien plus petit sous Chrome, Edge et Firefox | oui, en option (§3.34) | `bench/web-chargement` |
| WebCodecs pour la vidéo du jeu | Safari 26 (audio), 16.4 (vidéo) (`002` R13) | vidéo décodée sans copie par l'élément de page | oui (§3.35) | `bench/web-son` (partie vidéo) |
| WebTransport partout | Safari 26.4, mars 2026 (`002` R14) | latence réseau plus basse que WebSocket | oui, par `028` | `prep-web-transport` (étude de novembre) |
| Arbre d'accessibilité caché en éléments de page (chemin 2) | pratique des interfaces dessinées sur un canevas (inférence, `002` §1) | lecteur d'écran au chemin 2 | oui (§3.39) | `accessibility_tree_mirrors_ui` |
| Diffusion de l'image d'un jeu natif | Unreal, Pixel Streaming 2 (`001` §2) | aucun pour un export ; coût par joueur | non (DEC-214) | — |

### Notions tirées de Trillion3D

| Leçon, difficulté ou réglage relevé dans Trillion3D | Ce que cette spec en fait | Test ou banc qui couvre la difficulté |
|-----------------------------------------------------|--------------------------|---------------------------------------|
| Un jeu exporté est un dossier statique, sans serveur de jeu (`015` §1.2) | **retenu** pour les deux chemins | `exported_folder_is_static` |
| WebGPU seul ; appareil sans WebGPU refusé par son nom (`015` §1.1) | **retenu** : refus nommé, jamais de repli WebGL (DEC-142) | `no_webgpu_is_refused_by_name` |
| Pages de géométrie lues par requêtes de plage ; l'hôte doit les honorer (`015` §6.3) | **retenu** comme règle d'hébergement ; le serveur de développement les sert ; la vérification d'un hôte les essaie | `host_check_tests_range_requests` |
| Politique de sécurité de la page : `connect-src` et `'wasm-unsafe-eval'` requis, sinon refus (`015` §6.3, journal) | **retenu** : les fichiers d'en-têtes écrits par l'export les posent ; la page nomme la source manquante | `csp_without_wasm_eval_names_the_missing_source` |
| Sans isolation, la physique tourne sur un seul worker (`015` §6.3) | **retenu** et étendu : deux binaires au chemin 2, Document-Isolation-Policy en plus | `bench/web-fils` |
| Pas de rattrapage au-delà de 4 pas par image (`015` §7) | **dit** au rapport : au chemin 1, un ralenti au-delà se perd ; au chemin 2, notre rattrapage en durée (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §3.6) | `catchup_limit_is_reported` |
| Le compilateur d'assets ne se construit que sur macOS arm64 (`015` §7) | **bloqué et visible** ailleurs (DEC-142) ; demande au mainteneur (§3.18) | `export_on_unsupported_host_is_blocked` |
| Le niveau de l'éditeur est un document JSON versionné (version 6, lu le 2026-12-19) | **retenu** : l'export écrit ce document (Q-2) | `level_passes_target_reader` |
| Compteurs de pertes par code (`unsupported`, `*-dropped`) (`015` §9, EX-19) | **retenu** dans la forme du rapport ; nos codes | `no_silent_loss` |
| Les scripts tournent sur le fil principal de la page (`015` §1.2) | **dépassé** : notre module de jeu tourne dans un Worker (§3.13) | `game_module_runs_off_main_thread` |
| Le compilateur dans le navigateur demande jusqu'à 3584 Mo (`015` §1.1) | **sans objet** : l'export compile sur la machine de l'auteur, jamais chez le joueur | revue |

### Export web

Sans objet : ce système **est** l'export web. Ce qu'il réduit ou perd pour chaque fonction vient des
déclarations des modules (§3.3) et sort dans le rapport (§3.5).

## 9. Surface de commande

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) : lectures
(§9.1), actions (§9.2), outils de développement (§9.3), événements (§9.4), exemples (§9.5). Le domaine
est `project.web.*`, à côté de `project.bundle.*` (023).

### Réglages

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) : table complète
(`project.web.*`), défauts et origines, constantes gardées en dur et leur raison.

### Dans l'éditeur

Décision : DEC-063. Les panneaux sont faits des composants communs de l'interface (DEC-265) et
n'appellent que des commandes de §9.

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| ce qu'un export garderait, réduirait, perdrait : par fonction, par chemin, par navigateur, avec la cause | panneau « Export web » | `t3dd_editor` | `export-web-editeur` | `project.web.check` |
| lancer, suivre, annuler un export ; étapes et leur durée | panneau, barre de progression | `t3dd_editor` | `export-web-editeur` | `project.web.run`, `project.web.progress`, `project.web.cancel` |
| rapport du dernier export, filtrable par code | panneau | `t3dd_editor` | `export-web-editeur` | `project.web.report` |
| demandes à Trillion3D et leur état (attendue, livrée par le mainteneur) | panneau | `t3dd_editor` | `export-web-editeur` | `project.web.requests` |
| table de correspondance (nos noms, les siens) | vue en lecture | `t3dd_editor` | `export-web-editeur` | `project.web.mapping` |
| servir et ouvrir le jeu ; état du serveur, en-têtes servis, isolation obtenue | boutons et lignes d'inspecteur | `t3dd_editor` | `export-web-editeur` | `project.web.serve`, `project.web.open`, `project.web.serve.status` |
| essai d'un hôte : en-têtes, plages, type des `.wasm`, politique de sécurité | panneau | `t3dd_editor` | `export-web-editeur` | `project.web.host.check` |

Rien n'est accessible uniquement par ces panneaux : ils n'appellent que des commandes de §9.

## 10. Stack et dépendances

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) (§10)

## 11. Alternatives rejetées

| Alternative | Pourquoi elle était envisageable | Pourquoi elle est rejetée |
|-------------|----------------------------------|---------------------------|
| **Diffuser l'image d'un jeu natif** (la voie d'Unreal) | toutes les fonctions du natif, sans conversion | DEC-214 ; un serveur à GPU par joueur (`EW-F2`), latence de chaque geste (`EW-F3`), image en vidéo (`EW-F4`) |
| **Traduire la logique de jeu en TypeScript** | Trillion3D lit déjà du TypeScript | DEC-041 ; deux codes à tenir ; plus lent ; perd le déterminisme de nos maths |
| **Piloter l'éditeur de Trillion3D par ses actions MCP** pour bâtir le niveau | réutilise ses contrôles | demande un navigateur ouvert et l'éditeur lancé ; lent ; non reproductible ; dépend de noms qu'il renomme (Q-2) |
| **Lier le compilateur d'assets de Trillion3D comme bibliothèque** | un seul processus, plus rapide | DEC-077 : rien n'est lié ni copié ; il contient un simplificateur repris d'Unreal (T3D-14) |
| **Un seul binaire à fils**, imposant les en-têtes | un code, plus rapide | tout hébergeur sans en-têtes refuse le jeu (DEC-211) |
| **Un seul binaire sans fils** | marche partout | perd les cœurs quand la page est isolée ; Godot en est là (`002` §2) |
| **Repli WebGL 2** | couvre de vieux navigateurs | un second rendu à tenir ; perd le rendu piloté par le GPU ; DEC-142 : bloqué et visible plutôt que dégradé en silence |
| **Mémoire 64 bits** | plus de 4 Gio | refusée pour son coût seul : de 10 à 100 % de vitesse (`002` R2) ; tous les navigateurs garantis l'ont (Safari 27.3) ; `bench/web-memoire` mesure ce coût et peut rouvrir le choix |
| **Exceptions WebAssembly pour rattraper une panique** | reprise par système comme en natif | Cargo règle la panique pour tout l'exécutable ; `abort` est plus petit et plus sûr (T-WEB-2) |
| **Basis ETC1S par défaut** | fichiers les plus petits | qualité visible plus basse ; UASTC garde C-11 ; ETC1S reste une option par texture |
| **`spark.js` pour encoder sur le GPU** | technique de pointe, déjà écrite | programmes sous contrat payant en usage commercial ; hors liste blanche (DEC-061) |
| **`wasm-pack`** | outil courant | archivé (DEC-214) ; cargo, `wasm-bindgen` et `wasm-opt` appelés directement |
| **Cadence fixe 60 au web** | simple | DEC-116 : la cadence s'adapte au moteur web et au navigateur |
| **Mesurer la machine du joueur au premier lancement** | choix fin | DEC-363 : aucun banc chez le joueur ; le départ web vient des faits lus et plafonne à `moyen` (369) |

## 12. Plan de tests et de mesures

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) (§12.1 à §12.4)

## 13. Écarts, risques, questions ouvertes

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) (§13.1 à §13.5)

### Questions pour le mainteneur

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) (§13.6)

### Ce qui n'a pas pu être vérifié

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) (§13.5)

## 14. Découpage en lots

[007-api-commandes-reglages-tests-et-lots.md](007-api-commandes-reglages-tests-et-lots.md) (§14 à §14.3)

## 15. Précisions après validation

Une précision s'écrit dans le texte de la spec, à sa place (DEC-322). Un changement de promesse repasse
par le mainteneur : statut `SOUMIS`, puis `VALIDÉ` (DEC-264). Aucune à ce jour.

## 16. Validation

> Réservé au mainteneur. Un agent ne remplit jamais ce bloc.

- Statut : VALIDÉ
- Date : 2026-12-19
- Décision et remarques : validé par délégation du mainteneur (« je te laisse les relire et confirmer qu'elles feront une app plus rapide et optimisée qu'Unreal avec les mêmes fonctionnalités », 2026-12-19). Relecture : fonctions face à Unreal, défauts D1 à D16, état de l'art vérifié sur internet. Relue contre l'état de l'art du web 2025-2026 (Unreal n'exporte plus vers le web : comparaison à Unity 6 web, PlayCanvas et Bevy) et D1–D16 ; manques comblés : isolation qui marche sous Safari, chaîne de liaison de la physique C++ avec repli, faits de navigateurs mis à jour (MDN, décembre 2026), banc face aux moteurs web, classe de mémoire sans deviceMemory, premier geste du joueur. Deux faits restent à vérifier par leurs essais : WebAssembly dans le service hors ligne, coût de la mémoire 64 bits.

## Choix du mainteneur

- La licence de Trillion3D ne bloque rien : le mainteneur en est propriétaire. Elle est écrite une fois et mise dans chaque jeu exporté ; ses termes s'écrivent plus tard. À revoir si le jeu est diffusé à des tiers (DEC-038, DEC-367).
