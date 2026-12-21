# Étude R&D, mise à jour du 2026-12-18 : le code de jeu en Rust, les mods WebAssembly et les mécaniques prêtes

| | |
|---|---|
| **Sujet** | code de jeu (systèmes en Rust, rechargement, mods WebAssembly et leurs plafonds, mécaniques prêtes, modèles d'objets, sentinelle des systèmes) |
| **Date de l'étude** | 2026-12-18 |
| **Demandée par** | l'agent qui conduit les specs restantes (DEC-323, DEC-313) |
| **Complète** | `002-etudes-etude-code-de-jeu.md` (2026-11-18) et ses parties `003-…` et `004-…` ; renvoyée depuis `002-…` |
| **Spec couverte** | `001-etude-reference.md` (Unreal, lu dans son source) |
| **Ne refait pas** | le jeu livré (`023-jeu-livre-au-joueur`, dossier des mods : §3.43 de `030-…`), la physique (`027-physique`), l'animation (`019-animation`) |
| **Recherches** | 33 recherches web, 1 page lue (inutile), 4 lectures de crates.io (environ 65 crates), 5 lectures de Google Patents (19 pages, 4 sans réponse) ; aucun refus pour cause de limite |

Légende : **source** (page nommée, date, chiffre), **inférence** (mon raisonnement pour notre moteur), **non vérifié** (résumé, page non lue ou souvenir). Aucun chiffre ici n'est une mesure de notre moteur. Quand un chiffre vient d'un tiers, je donne son matériel. Plusieurs pages sont des blogs ou des forums : je le dis quand le chiffre en dépend.

---

## 1. Ce qui est décidé, et ce que cette mise à jour tranche

| Décision | Ce qu'elle fixe pour ce sujet |
|---|---|
| DEC-203 | trois couches : données rechargées partout, code Rust rechargé sur le poste (`subsecond`), mods en WebAssembly seulement ; jeu livré statique |
| DEC-204 | une panique dans un système est attrapée ; le système est suspendu et signalé |
| DEC-205, DEC-206 | design `mecaniques-de-jeu.md` ; caméra par ressort amorti **sans zone double** ; dialogues sans langage embarqué ; XAG 107 |
| DEC-313 | chercher la meilleure technique à chaque design |
| DEC-323 | Unreal est le concurrent à battre, jamais un modèle |
| DEC-332 | on n'emploie jamais une technique brevetée ; on s'en inspire pour faire mieux par une autre voie |
| DEC-343, DEC-350 | mods interprétés sur Mac ; mods compilés à la volée en réglage éteint |
| DEC-352 | mods sous trois plafonds (objets, temps par pas, mémoire), arrêt du mod seul ; poignées typées ; modèles d'objets en données ; un module d'entrées ; sauvegarde des champs marqués ; sentinelle de fond (signale, suspend, arrête avec rapport) |

**Ce que cette mise à jour tranche :**

1. Le brevet de caméra de Unity vise aussi **une seule zone douce**, sans zone dure. L'interdit de DEC-206 est trop étroit (§3).
2. Un plafond de « temps par pas » en temps réel est non déterministe. Il désaccorde serveur et client en retour arrière (§5.3).
3. La mémoire propre d'un mod WebAssembly échappe à la photo du monde. Il faut l'en sortir (§5.4).
4. Le rechargement natif multi-crates progresse (Subsecond 0.8, alpha) mais n'est pas prêt (§4).
5. Une sentinelle active par défaut, système par système, bat le détecteur d'Unreal, éteint par défaut (§7).

---

## 2. Ce qui a changé depuis le 2026-11-18

| Sujet | Étude du 2026-11-18 | Au 2026-12-18 | Source |
|---|---|---|---|
| Wasmtime | 44.0.x ; `030-…` cite 49.0.3 | **51.0.2**, publié le 2026-12-17 ; une version majeure environ chaque mois (43 : 2026-03-20 ; 46 : 06-22 ; 49 : 09-21 ; 50 : 10-20) | crates.io ; notes de version Wasmtime |
| Wasmi | non étudié | **2.0.6** (2026-12-11) ; carburant stable ; appel reprenable après manque de carburant | notes de version Wasmi |
| Subsecond | 0.7.10 « expérimental », crate de tête seule | 0.7.10 stable ; **0.8.0-alpha.4** (2026-11-27) ; `dx serve` active le correctif **par défaut** depuis le 2026-05-08 | crates.io ; PR 5506 de Dioxus |
| Bevy | 0.18 | **0.20.1** (0.19 : 2026-06-19, scènes BSN ; 0.20 : 2026-10-08, paniques rattrapées) | notes de version Bevy |
| Licences non lues | `hot-lib-reloader`, `libloading`, Fyrox, `bevy_enhanced_input`, Yarn Spinner, `cargo-nextest`, outil de Dioxus | **lues** : toutes dans la liste de `deny.toml` (§10) | crates.io, 2026-12-18 |
| Éditeur de liens `wild` | 0.6 à 0.10 | **0.11.0** (2026-10-24) ; port Mach-O présent, éteint par défaut ; liaison incrémentale non faite | notes de version `wild` |
| Cranelift pour le code de jeu | nuit seulement | toujours nuit ; composant disponible sur macOS aarch64 ; **pas de déroulage de panique sur macOS ni Windows** | README de `rustc_codegen_cranelift` |
| WASI | 0.2 | **0.3 ratifié le 2026-06-11** ; 0.3.1 le 2026-08-11 | Bytecode Alliance ; wasi.dev |
| Unreal | 5.8 lu dans le source | 5.8 sortie le 2026-06-17, « dernière version majeure d'UE5 prévue » ; Live Coding toujours Windows ; Mover toujours expérimental | forum Epic ; page Epic du 2026-06-23 |
| Unity | DOTS | Unity 6.7 LTS (2026-12-04) : **MethodReload** (interpréteur sur appareil) | blog Unity 2026-10-22 ; forum Unity |
| Rust cible WebAssembly | non lu | `wasm32-wasip2` : niveau 2, stable ; `wasm32-wasip3` : niveau 3 ou stable depuis Rust 1.100, **les pages se contredisent** | wasi.dev ; Component Model (§14) |

---

## 3. Brevets : revendication 1 lue

Méthode : pages Google Patents, texte de la revendication 1. Google marque statut et dates comme des suppositions. Je ne donne aucun avis juridique : la ligne « voie sûre » est de l'**inférence**. Le conseil en brevets de DEC-206 relit ces lignes avant les designs.

| Brevet | Titulaire | Statut (Google) | Revendication 1, en mots simples | Voie sûre, sans refaire pareil |
|---|---|---|---|---|
| **US 11,508,116 B2**, caméra (famille CA 3056269, WO 2018/167319, US 2018/0276874) | Unity IPR | actif ; priorité 2017-03-17, fin supposée 2038 | une **zone douce** à l'écran autour d'une zone cible ; hors de la zone douce, la **vitesse de suivi dépend de la distance** à la zone (lente près, rapide loin) ; la caméra se réoriente à cette vitesse. **La zone dure est en revendication 2.** | **aucune zone d'écran, même une seule** : le ressort amorti agit sur tout l'écart, sans bande ni zone morte de cadrage |
| CA 3056269 C et US 2018/0276874 A1 | Unity IPR | idem | zone douce **et** zone dure ; temps de suivi selon l'écart | idem. L'étude du 2026-11-18 ne lisait que cette forme-là. |
| US 11,468,626 B2 (même famille) | Unity IPR | actif | **non lu** (page sans réponse) | à faire lire |
| **US 9,327,191 B2** | Nintendo | actif ; fin supposée 2033-10-06 | mode de visée libre : choisir **automatiquement** entre deux vues quand le repère de visée **recouvre** le personnage affiché | l'exemple de « visée d'épaule » ne bascule jamais de vue de lui-même selon ce recouvrement ; la bascule est un geste du joueur ou une règle du jeu |
| **US 11,847,433 B2**, rechargement | Microsoft | actif ; fin supposée 2041-12-04 | application **sous débogueur** ; deux modes : « modifier et continuer » si l'application est **suspendue** (mise à jour en place), rechargement à chaud sinon (nouvelle entité en mémoire, ancienne gardée) ; puis affichage de l'état de débogage des deux versions | notre rechargement ne choisit pas son mode selon un état de suspension de débogueur ; l'état vit dans le monde, pas dans des entités en mémoire à deux versions ; aucun outil de débogage ne montre « deux versions du code » |
| US 11,249,879 B2 | (non lu) | actif ; fin supposée 2040-05-22 | **instantanés de conteneurs** (Docker), service de capture, service de mise en conteneur, profil exportable ; le remplacement à chaud est en revendication 3 | ne pas bâtir de voyage dans le temps sur des instantanés de conteneurs (notre photo de pas est autre chose) |
| **US 8,517,839 B2**, sauvegarde | Nintendo | actif ; fin supposée 2031-10-11 | sauver l'état d'exécution avec une **capture d'écran liée**, **afficher les captures avec l'écran du jeu pendant l'exécution**, choisir une capture, restaurer l'état | le choix de partie se fait dans un menu qui remplace la vue du jeu, jamais en vignettes posées sur le jeu qui tourne (non tranché : conseil) |
| US 6,811,490 B2 (deux copies de la sauvegarde) | (non lu) | **expiré** | — | notre écriture atomique et nos générations gardées sont libres |
| US 5,971,856 A (progression de jeu) | (non lu) | **expiré** | — | libre |
| US 7,470,195 B1 (caméra de jeu de tir en escouade) | Microsoft | **expiré**, 2024-11-26 | — | libre ; retirer de la liste du conseil |
| US 2021/0038983 A1 (sauvegarde pour le jeu en nuage) | Sony | « accordé » (numéro non lu) ; priorité 2014-12-31 | système de jeu en nuage : un gestionnaire d'état prend l'état d'une instance de jeu en pause à un point **non prévu** | vise le jeu hébergé en centre de données ; notre sauvegarde est celle d'un monde (DEC-137) ; non tranché |
| Familles « attributs de personnage » de Sony (US 8,172,656 et suivants) | Sony | priorité 2003-02-11 | tables d'attributs statiques, dynamiques et « méta », avec entraînement | probablement échues (**inférence**, dates non lues) ; notre attribut est « base + pile de modificateurs » |
| US 9,700,796 B2 (progression de capacités) | Daybreak | actif ; fin supposée 2031-10-08 | **non lu** | notre module de capacités n'a pas de progression : à lire si on en ajoute |

**À retenir.** Une seule ligne change nos décisions : la caméra. Les autres confirment les voies de DEC-203 et DEC-300. Une recherche ne prouve pas l'absence de brevet : rien trouvé sur les modificateurs et les effets (**non vérifié**).

---

## 4. Rechargement du code : ce qui existe, et comment battre Unreal

### 4.1 Rust

| Moteur ou outil | État au 2026-12-18 | Limites écrites | Licence | Source |
|---|---|---|---|---|
| **Subsecond** 0.7.10 (stable) et **0.8.0-alpha.4** | `dx serve` active le correctif par défaut depuis 0.7.9 (PR 5506, 2026-05-08) ; correctif aussi pour wasm32 ; iOS appareil impossible (signature) | doc 0.7.10 : seule la crate de tête est corrigée ; variables locales aux fils remises à zéro ; changer la disposition d'une structure n'est pas géré ; destructeurs des nouvelles statiques jamais appelés | MIT OR Apache-2.0 | docs.rs ; crates.io |
| Subsecond, **modes workspace** | l'alpha 3 envoie des correctifs de crates de bibliothèque ; ticket 6099 (2026-11-21) : sous Windows MSVC, le programme meurt par débordement de pile dès qu'une fonction corrigée est appelée (le rapporteur soupçonne une récursion dans la table de sauts) ; ticket 5314 ouvert (2026-02-14) : `dx` ne suit pas toutes les crates | **non prêt** ; c'est la limite lourde de l'étude du 2026-11-18 §7.2, levée seulement en alpha | — | tickets Dioxus |
| **Bevy** 0.17 à 0.20 | `hotpatching` depuis 0.17 (2025-09-30) : systèmes seulement, crate de tête, pas wasm, pas de changement de paramètres | état en 0.20 : **non vérifié** | MIT OR Apache-2.0 | notes de version 0.17 |
| **Fyrox** 1.0.1 (1.0.0 : 2026-03-29) | rechargement de greffons en bibliothèque dynamique ; état des entités du greffon sérialisé dans un tampon (trait `Visit`) ; pas sur wasm ni Android | objets-trait piégés ; objets orphelins repérés par réflexion sur le nom de l'assemblage ; « très nouveau et expérimental » | MIT | livre de Fyrox ; docs.rs |
| **godot-rust** 0.5.6 (2026-11-22) | Godot sauve les propriétés marquées « stockage », **détruit l'instance Rust**, en crée une neuve, restaure par les accesseurs ; ce qui n'est pas marqué est perdu | `ready()` ne rejoue pas ; plantages macOS corrigés en 0.4.1 et 0.5.6 | **MPL-2.0** (crate `godot` 0.5.6, crates.io) : hors liste (DEC-061) | docs de godot-rust |
| `hot-lib-reloader` 0.8.2 (2025-08-11) | bibliothèque dynamique ; dernière mise à jour il y a 16 mois | `TypeId` changent (étude du 2026-11-18) | MIT | crates.io |

**Constat.** Chaque moteur Rust garde l'état de la même façon : sérialiser avant, restaurer après (Fyrox, Godot) ou jeter l'état (Subsecond). Aucun ne garde l'état **dans le monde du moteur**. Notre ECS, lui, le garde (étude du 2026-11-18, §3.2).

### 4.2 Les concurrents

| Moteur | État | Limites | Source |
|---|---|---|---|
| **Unreal** | Live Coding (intégration de Live++) corrige le code machine ; macOS et Linux retombent sur l'ancien Hot Reload | Windows seulement en pratique ; absent sur consoles et mobiles ; sans « réinstanciation » d'objets, un changement de structure donne des plantages | doc Rider, 2025-12-16 ; doc Epic Live Coding |
| **Unity** 6.7 LTS (2026-12-04) | **MethodReload** : on tague une méthode, on la modifie ; sur appareil, l'éditeur compile et **l'appareil interprète** | sous-ensemble de C# ; **aucun champ ni classe nouveau** ; seules les méthodes étiquetées ; interprété donc plus lent ; paquet expérimental `com.unity.pipeline` | blog Unity 2026-10-22 ; doc du paquet 1.1.0 |
| Unity, outil tiers « Fast Reload » | Boss Room, 205 scripts : **17,6 s → 1,6 s** | chiffre du vendeur, Unity 6000.3, matériel non donné | fiche Asset Store |
| Unity, avenir | éditeur sous CoreCLR en 6.8 : fin du rechargement de domaine ; en 6.7, chaque objet de jeu est une entité | annonces « sujettes à changement » | Unite Tokyo, 2026-11-16 |

### 4.3 Comment battre Unreal

| Axe | Unreal | Nous | Gain |
|---|---|---|---|
| Plateformes | Windows, produit fermé | Windows, Linux, macOS par Subsecond (MIT OR Apache-2.0) ; données partout | un outil libre sur trois systèmes (source : docs.rs ; doc Rider). À prouver par banc. |
| Changement de structure | réinstanciation, plantage sinon | **jamais de réinstanciation** : l'état est dans le monde ; une disposition changée passe par la sérialisation et la migration de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | pas de pointeurs d'objets à nettoyer (inférence ; doc Epic) |
| Appareil sans JIT | rien | **pari** : profil de développement où des systèmes du projet tournent en WebAssembly interprété (même API que les mods) sur iOS et consoles ; Rust complet, pas un sous-ensemble | Unity livre un interpréteur pour cela, limité à un sous-ensemble de C# (source) ; Subsecond ne couvre pas l'appareil iOS (source). **Inférence, à mesurer.** |

**Rappel prudent.** Le correctif natif n'est pas prêt pour plusieurs crates. L'étude du 2026-11-18 le disait ; l'alpha 3 de Subsecond le confirme (ticket 6099). Le banc `prep-recharge-code` reste la porte (DEC-203).

### 4.4 Compilation de développement

- **Cranelift** : nuit seulement. Le README dit : le déroulage de panique est « expérimental et non pris en charge sur Windows et macOS », et `-Cpanic=abort` est actif par défaut (source). **Inférence :** un profil de développement sous Cranelift ne peut pas essayer DEC-204 (attraper une panique) sur macOS. Les tests de panique restent sous LLVM.
- **Gain Cranelift** : de négligeable à environ 30 % sur une crate du banc de rustc, 12 % de mieux que LLVM sur Zed avec `line-tables-only`, mesures de fév. 2026 sur une machine à 16 cœurs (source : objectifs de projet Rust 2026). Le gain reste modeste.
- **`wild` 0.11.0** : Linux, wasm32 ; Mach-O « peut se lier lui-même » mais reste éteint par défaut ; liaison incrémentale « planifiée, non faite » (source : notes de version, 2026-10-24). **Pas encore une réponse sur macOS.**

---

## 5. Mods WebAssembly : plafonds, déterminisme, interpréteurs, interface

### 5.1 Wasmtime en 2026

| Point | Ce que disent les sources | Source |
|---|---|---|
| Version et licence | 51.0.2 (2026-12-17) ; Apache-2.0 WITH LLVM-exception | crates.io |
| Rythme | une version majeure environ chaque mois ; avis de sécurité en 2026 : GHSA-852m-cvvp-9p4w (41.0.4, 2026-02-24, limites de ressources de WASI **à activer soi-même**) et GHSA-x84v-gj2h-g759 (47.0.4, 2026-08-20, allocation d'hôte pilotée par l'invité, flux WASI 0.3) | notes de version |
| Carburant | compte des instructions ; **coût réglable par opérateur depuis la 43** (2026-03-20) ; copies en bloc facturées selon la taille depuis la 46 ; facturées **après** l'opération depuis la 49 | notes de version 43, 46, 49 |
| Époque | compteur global qu'un fil de l'hôte incrémente ; « jusqu'à 2 à 3 fois plus rapide » que le carburant dans certaines mesures ; **ne coupe pas** `memory.copy` en cours : borner la mémoire par un `ResourceLimiter` | doc `Config::epoch_interruption` |
| Ni l'un ni l'autre | n'aident un invité bloqué dans un appel d'hôte | même page |
| Mémoire | `ResourceLimiter` par magasin ; l'allocateur en réserve (« pooling ») réserve **environ 4 Gio d'adresses par mémoire**, soit au plus environ 32 000 mémoires sur 47 bits ; `Engine::release_idle_pool_memory` depuis la 50 | doc `PoolingAllocationConfig` ; notes de version 50 |
| Instances | première instanciation 0,10 ms, suivantes **0,02 ms** (module de 213 ko, Apple M1 Max, Wasmtime 49) | spike Kalem, D28 |

### 5.2 Vitesse : natif, Pulley, Wasmi

| Mesure | Résultat | Matériel et version | Source |
|---|---|---|---|
| Analyse de 10 Mo, Cranelift | **1,4 fois** le natif (54 ms contre 40 ms) | M1 Max, Wasmtime 49 | spike Kalem, 2026-09/10 |
| Même charge, Pulley | **29 fois** (1 176 ms) | idem | idem |
| Même charge, Wasmi 0.40 + couche de composants | 17 fois (684 ms) | idem | idem |
| Analyse de 10 ko (une frappe) | natif 0,02 ms ; Cranelift 0,04 ms ; Pulley 1,07 ms ; Wasmi 0,56 ms | idem | idem |
| CoreMark | Cranelift 30 086 ; Winch 13 598 ; **Wasmi v2 4 286** ; Pulley 1 786 ; WAMR 1 420 | M2 Pro ; Wasmtime v46 ; Wasmi 2.0.0-beta.10 | dépôt `wasm-coremark-rs` |
| Pulley, doc officielle | « environ **10 fois** plus lent que le natif » | — | docs.wasmtime.dev |
| Pulley, appels asynchrones | « ne peut pas encore » (propos d'une réunion, **de seconde main**) | 2026-05-13 | communauté wasmCloud |

**Lecture.** Les deux chiffres de Pulley (10 fois contre 29 fois) viennent de charges différentes. Je ne les fusionne pas. À 120 images par seconde, un pas dure 8,3 ms (**inférence**) : un mod qui coûte 0,1 ms en natif coûte entre 1 et 3 ms sous Pulley. Wasmi 2 mesure environ 2,4 fois Pulley sur CoreMark (M2 Pro, version bêta). Un banc dira (§13). Le dossier des mods de `030-…` §3.43 retient Pulley ; cette mise à jour ne le conteste pas, elle propose un banc.

### 5.3 Carburant ou époque : le déterminisme décide

La doc de Wasmtime sur l'exécution déterministe dit : **pour interrompre, prendre le carburant, pas l'époque** ; activer la canonicalisation des NaN ; rendre le SIMD relâché déterministe ; borner la croissance de mémoire ; ne donner aucun import non déterministe. Elle précise que l'époque est non déterministe (source : docs.wasmtime.dev, page « Deterministic Execution »).

| Coût mesuré sur une analyse de Markdown | Cranelift | Pulley |
|---|---|---|
| Carburant | +31 % | +35 % |
| Époque | +21 % | +24 % |

(Source : Kalem D28 ; M1 Max ; Wasmtime 49. Les deux arrêtent une boucle sans fin.)

**Inférence pour DEC-136 et DEC-352.** Tout est multijoueur ; l'autorité est rejouée et corrigée par retour en arrière. Si un mod s'arrête à l'instruction N sur le serveur et à l'instruction N+40 sur le client à cause d'un chronomètre, les deux mondes divergent. Le plafond « temps par pas » doit donc se compter en **carburant**. L'époque sert de **filet** (le mod bloqué dans une copie énorme ou le poste surchargé) et ne décide jamais du monde. Question Q1.

Réglages à fixer par banc : coût par opérateur (carburant ≈ temps), `cranelift_nan_canonicalization` (une bibliothèque tierce note environ **2 fois** plus lent sur une multiplication de matrices en `f32` ; source : doc de la crate `afterburner`, **non vérifiée par un banc ici**), `relaxed_simd_deterministic`, `memory_init_cow` désactivé si le carburant doit être égal sur toutes les plateformes (source : doc Wasmtime).

### 5.4 L'état d'un mod ne doit pas vivre dans sa mémoire

**Constat.** La mémoire linéaire d'un module est invisible à la photo du monde (DEC-136). Un retour en arrière la laisserait dans le futur. Factorio règle ce cas depuis des années : seul le tableau `storage` est sauvé et synchronisé ; `on_load` n'a pas le droit d'y écrire ; tout état hors `storage` donne un désaccord (source : doc Factorio, « Data lifecycle » et « Storage »). Oxeon (mods Bevy, MIT OR Apache-2.0, version 0.0.15, jeune) remet à zéro le tas **après chaque appel** et applique les écritures du mod **après** le retour du système, tout ou rien (source : doc de Oxeon, date non lue).

**Inférence, à prouver :** un mod n'a **aucun état propre**. Tout ce qu'il retient vit dans des composants que le jeu lui expose (et que DEC-352 marque pour la sauvegarde). L'instance est neuve ou remise à zéro à chaque appel : 0,02 ms mesurés ailleurs (§5.1). Cinq effets :

1. le retour en arrière et le rejeu restent corrects sans photographier la mémoire du mod ;
2. remplacer un mod à chaud est trivial : on change le module entre deux pas ;
3. la sauvegarde ne contient que les champs marqués (DEC-352) ;
4. un mod ne fuit rien d'un appel à l'autre ;
5. le plafond mémoire devient un plafond **par appel**, plus simple à déclarer.

Coût : une migration de la forme de l'état d'un mod passe par les migrations de composants, déjà là (`docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md`). Question Q2.

### 5.5 Le travail que le mod demande à l'hôte coûte du carburant

Oxeon facture **1 000 unités de carburant par commande** (`spawn`, `insert`, `despawn`), message ou journal, plus 1 par 4 octets copiés, et plafonne chaque appel à 100 000 commandes et 16 Mio copiés (source : doc de Oxeon). Raison : l'hôte travaille pour le mod sans que les instructions du mod le comptent. **Inférence :** c'est la bonne façon de tenir le « plafond d'objets » de DEC-352 : le nombre d'objets créés par pas est borné **et** facturé. Un mod ne peut pas faire créer un million d'entités pour quelques instructions.

### 5.6 Coût des appels : un appel par lot

| Appel | Temps | Matériel et source |
|---|---|---|
| Hôte vers module de base, typé | 27 ns | nombre du PR 10643 de Wasmtime (2025) ; matériel non donné ici |
| Module de base vers hôte, typé | 7 ns | idem |
| Hôte vers **composant**, typé | 55 à 62 ns | idem |
| Hôte vers composant, autre mesure | **670 ns** (contre 27 ns pour le module de base) | liste Zulip de Wasmtime, 2026-08-25 ; la prise en charge de la concurrence était active ; la désactiver gagne environ 50 % |
| Import d'hôte depuis un composant | 83 ns → 13 ns | PR 13876, **ouvert** ; M5 Max en machine virtuelle |

Le coût d'entrée est payé à la frontière **hôte vers invité**, pas de l'invité vers l'hôte (propos d'un mainteneur, même fil). **Inférence :** un appel par mod et par pas, avec des lots (colonnes de composants), pas un appel par entité. Mille entités à 670 ns font 0,67 ms par pas : acceptable, mais le lot reste moins cher.

### 5.7 L'interface : composants (WIT) ou modules de base

- WASI 0.3 est ratifié (2026-06-11) ; Wasmtime 46 et suivants l'activent ; `wit-bindgen` 0.64.1 génère des liaisons Rust (Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT).
- Un mod de jeu n'a besoin d'**aucun** import WASI : aucune horloge, aucun fichier, aucun réseau. L'interface WIT serait la nôtre seule (**inférence**).
- Gain « moins de code à écrire » : liaisons typées générées pour le jeu et pour l'auteur de mod, version d'interface dans le fichier. Perte : appel d'entrée plus cher (§5.6), et Wasmi n'a pas de modèle de composants dans sa version de base (la couche tierce de Kalem ne tenait que Wasmi 0.40 : **non vérifié pour Wasmi 2**).
- L'auteur de mod compile en `wasm32-wasip2` (niveau 2, stable). Pour `wasm32-wasip3`, les sources se contredisent (§14).

Question Q4 (interpréteur) et Q5 (composants ou modules de base).

### 5.8 Extism, Oxeon, wasvy : ce qu'ils apportent

| Outil | Licence, version | Ce qu'il fait | Pourquoi pas une dépendance |
|---|---|---|---|
| **Extism** | BSD-3-Clause, 1.42.0 (2026-12-07) | manifeste : `max_pages`, `timeout_ms` (**époque**, l'arrêt n'est pas récupérable), `allowed_hosts`, `allowed_paths` | pas de notion de monde ni de carburant ; il refait nos trois plafonds en moins précis ; Wasmtime reste dessous |
| **Oxeon** | MIT OR Apache-2.0, 0.0.15, début de développement | mods dans Wasmtime pour Bevy 0.20 ; carburant par appel et par image ; politique d'échec choisie par le jeu (`Strict`, `Always`, `Custom`) ; autorisations **par mod** annoncées, pas faites | langage et liens propres à Bevy ; bonne source d'idées (§5.4, §5.5) |
| **wasvy** | licence non lue | mods WASI pour Bevy ; rechargement à chaud ; gestion d'erreur sans panique **pas faite** | expérimental |

### 5.9 Battre Unreal

Unreal n'isole que Verse : plafond de 9 s par défaut, 120 s au cuiseur, toutes erreurs « irrécupérables » (étude `001-…` §18.1). Les scripts visuels et le code natif n'ont aucune isolation (§15 de `001-…`). Nous : pas de code natif de tiers (DEC-343) ; carburant déterministe ; état dans le monde ; arrêt du mod seul. Le plafond de 9 s se compte en temps réel : il n'est pas rejouable. **Gain, source `001-…` + docs Wasmtime : des mods rejouables et rembobinables, ce que Verse ne promet pas** (inférence ; la réplication de GAS et Verse n'est pas lue en entier).

---

## 6. Autres bacs à sable : ce qu'on en retient

| Jeu ou moteur | Fait | Source | Retenu pour nous |
|---|---|---|---|
| **Roblox, Luau** | un rappel d'interruption est appelé « un jour » à chaque appel de fonction ou tour de boucle ; le gardien de Roblox coupe un script après 10 s dans Studio (réglable) ; **un appel C long n'est pas interruptible** ; mémoire bornée par l'allocateur de l'hôte ; code de confiance et code tiers dans des machines distinctes | luau.org/sandbox | un plafond ne vaut que là où le code repasse par un point de contrôle ; notre mod le fait par construction (carburant) ; nos systèmes natifs, non : d'où la sentinelle (§7) |
| Roblox, temps | la limite compte depuis la dernière reprise ; compiler un module énorme suffit à la dépasser (mai 2026) | forum Roblox, 2026-05-15 | compter le carburant **par appel**, pas le temps de chargement |
| **Factorio** | chaque mod a son état Lua ; seul `storage` est sauvé ; `on_load` ne peut rien écrire ; **les migrations sont des fichiers dont le nom est noté dans la sauvegarde et rejoués une fois** ; le client qui rejoint reçoit une sauvegarde déjà migrée ; un rapport de désaccord contient les deux sauvegardes | doc Factorio | §5.4 ; §8 |
| **Minecraft (Java)** | aucun bac à sable pour les mods ; la campagne « WeedHack » : plus de **3 820 fichiers JAR malveillants** depuis janvier 2026 | McAfee Labs, 2026-06-02 ; analyse de fractureiser | « pas de code natif de tiers » est une fonction de sécurité, pas une limite |
| Mods de serveur Minecraft en Rust (Calcite) | plugins WebAssembly sous Wasmtime ; **chaque capacité accordée une à une** ; budgets par appel | calcitemc.com | autorisations par mod : à prévoir dans le registre (DEC-352, point 4) |

---

## 7. Sentinelle d'un système qui ne rend plus la main

DEC-352 fixe la forme : signaler, suspendre, puis arrêter avec un rapport. Cette partie dit comment les autres le font et comment faire mieux.

### 7.1 Ce que font les autres

| Acteur | Fait | Défaut | Source |
|---|---|---|---|
| **Unreal** | détecteur de blocage par battement de cœur du fil de jeu | **éteint** (`HangDuration = 0`) ; si allumé, minimum 5 s ; absent de l'éditeur, du profil Debug, sous débogueur ; un blocage = un fil, pas un système | billet Bugnet 2026-11-29 (de l'auteur du billet, lu sur les sources 5.3 et 5.4 : **de seconde main**) |
| **Sentry** (greffon Unreal et SDK natif) | battement à chaque image ; fil de garde qui **suspend le fil bloqué, lit sa pile, le relance**, puis envoie un événement ; pause pendant les chargements | délai 5 s, éteint par défaut | doc Sentry 2026-12-03 ; blog 2026-12-07 |
| Moteur « mowo » | battement par image, plus un battement des fils de rendu à chaque travail ; **rapport de blocage avec la pile de chaque fil sans tuer le jeu** ; l'écriture se fait **par un autre processus** | 60 s ; GPU 30 s ; « à-coup » 2 000 ms en Debug | doc mowo, 2026-12-13 |
| Luau | interruption à chaque appel et tour de boucle | 10 s dans Studio | luau.org |
| Rust | **aucun moyen sûr de tuer un fil** ; `catch_unwind` n'attrape que les paniques par déroulage | — | référence Rust, « Panic » |
| **Bevy 0.20** | une panique dans un système, une commande ou un observateur devient une **erreur** envoyée au gestionnaire de repli ; par défaut, il paniquera à nouveau | — | notes de version 0.20, 2026-10-08 |

### 7.2 Lire la pile d'un autre fil, en Rust

- Linux, Android, Apple : on envoie un signal au fil, qui lit **sa propre** pile. Le gestionnaire alloue, ce qu'un gestionnaire de signal ne doit pas faire ; à n'employer qu'au bord de l'arrêt (source : projets `horizon-threads` et `fresh`, code ouvert, lus le 2026-12-18).
- Capture depuis un **autre processus** : `minidumper` 0.11.0 et `crash-handler` 0.8.1 (MIT OR Apache-2.0), `minidumper-child` 0.7.1 (MIT OR Apache-2.0) ; le moniteur écrit le fichier de vidage de l'extérieur (source : docs.rs ; crates.io). **Non vérifié :** leur tenue sur macOS arm64 en pause volontaire, hors plantage.
- Chaque voie demande du code non Rust (signaux, appels système). **Inférence :** une crate-frontière (DEC-083, DEC-086), après recherche d'une crate à interface sûre. Les crates ci-dessus sont des candidates, pas une demande.

### 7.3 Combinaison recommandée (inférence)

1. **Un battement par système**, pas par fil : une écriture atomique de 32 bits au début et à la fin (le montage classique d'un « watchdog » de serveur de jeu). Coût à mesurer pour 10³ systèmes (§13).
2. **Étage 1 : signale.** Au-delà de `T1`, un événement, un message nommant le système, sa source et le pas ; la pile du fil si la plateforme le permet.
3. **Étage 2 : suspend.** Le système est marqué « suspendu au prochain pas ». Cela n'agit **que** s'il rend la main ; la sentinelle le dit.
4. **Étage 3 : arrête.** Au-delà de `T3`, la sentinelle écrit le rapport (piles de tous les fils, version, dernières commandes, empreintes d'état) **avant** d'arrêter, de préférence par un processus voisin.
5. **Exceptions déclarées :** chargement, compilation de shaders, pause du débogueur (comme Sentry et Unreal). Un système long déclare sa portée.
6. **Tous les seuils sont des réglages à défaut** (DEC-029). Les valeurs viennent du banc, pas d'ici.
7. **Mods : aucune sentinelle.** Le carburant les arrête déjà, et à une date rejouable.

**Battre Unreal :** éteint par défaut chez Unreal, global au fil de jeu, absent de l'éditeur ; chez nous, actif par défaut en jeu livré, **par système**, avec suspension puis rapport. Gain visé : un blocage nomme le système fautif sans lecture de vidage (source : Bugnet ; Sentry).

---

## 8. Sauvegarde versionnée et migration

Ce que l'étude du 2026-11-18 §4.5 recommandait tient. Ajouts datés :

| Source | Ce qu'on en retient |
|---|---|
| **DataFixerUpper** (Mojang, MIT) | un *schéma* par version, une *correction* par pas entre deux versions voisines, un constructeur qui **optimise la chaîne en un seul convertisseur** ; chaque fichier et **chaque morceau de monde** porte son numéro de version ; migration **paresseuse** : un morceau est converti à son premier chargement ; porte à sens unique, sauvegarde conseillée avant migration, avertissement si le fichier est plus récent |
| **Factorio** | migrations en fichiers, nom noté dans la sauvegarde, rejouées une fois ; migrations JSON pour les renommages (un renommage garde l'identité de l'objet) |
| `upsave` 0.1.0 (MIT, publiée le **2026-12-18**) | écrit un squelette de migration en différant le schéma courant d'un instantané ; migrations destructives marquées ; sauvegarde de chaque version avant migration ; secours sur la dernière bonne copie ; empreinte du schéma BLAKE3 |
| `bevy_save` 2.0.1+4 (MIT OR Apache-2.0, 2025-08-16) | un `Migrate` par type, versions en chaîne ; **avertit que `Entity` n'est pas stable** et qu'un changement de composants casse les sauvegardes |
| Pratique 2026 (billets du 2026-07-26 et du 2026-09-06) | version dès la version 1 ; compatibilité **dirigée** (le nouveau lit l'ancien) ; migrer **avant** que le jeu voie les données ; conserver des sauvegardes anciennes comme fichiers d'essai ; migrer à la lecture et garder l'original tant que la neuve n'est pas écrite |
| Brevets | les deux brevets d'écriture sont expirés (§3) ; un seul est vivant (vignettes sur le jeu) |

**Battre Unreal.** Unreal écrit en place, sans fichier provisoire, et laisse la migration au jeu (`SCR-F15`, `SCR-F16`, `001-…` §17.3). Nous avons déjà l'écriture durable de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` §3.13 et DEC-300. **Ce que cette étude ajoute (inférence) :**

1. une enveloppe : marque, version du format, version du jeu, longueur, somme de contrôle, codec ;
2. migration **à la lecture**, un pas à la fois, fonctions pures, puis validation, puis seulement alors le monde ; l'original reste intact jusqu'à l'écriture de la neuve ;
3. migration **paresseuse par cellule** pour un monde ouvert, par le chemin de « lot d'origine » (DEC-195) ;
4. squelette de migration **généré** à partir de la réflexion des types (§14, Q6) ; le corps reste écrit à la main ;
5. un fichier d'or par version publiée (T-DOC-6) ; refus d'une sauvegarde plus récente, sans écraser.

---

## 9. Mécaniques prêtes : ce qui a bougé

### 9.1 Caméra
Voir §3 : aucune zone d'écran. Unreal lui-même livre un mode de marche par **deux ressorts** (vitesse et rotation) dans Mover depuis 5.7 (blog Epic, 2025-12-03) : le ressort amorti est une pratique reconnue (source). Les « Gameplay Cameras » d'Unreal sont expérimentales en 5.8 (inventaire tiers des modules, 2026-10-17 : **seconde main**). Revendication 1 de US 9,327,191 : pas de bascule automatique de vue selon le recouvrement du repère de visée.

### 9.2 Entrées
- Licences lues : `bevy_enhanced_input` 0.27.2 (MIT OR Apache-2.0 ; **se dit inspirée de l'app de référence**, donc ni ses noms ni son découpage), `leafwing-input-manager` 0.22.0 (MIT OR Apache-2.0), `gilrs` 0.11.2 (Apache-2.0/MIT), `sdl3` 0.23.0 (MIT ; la licence de SDL3 lui-même : **non vérifiée**).
- Nous gardons « intentions » et un seul module d'entrées avec remappage (DEC-352).

### 9.3 Capacités, effets, mouvement
- **Unreal :** GAS n'est pas marqué Bêta ni Expérimental en 5.8 (inventaire tiers) ; Mover reste **expérimental depuis 5.4**. Un ingénieur d'Epic, 2026-08-25 : « nous voulions la bêta pour 5.8, nous n'étions pas prêts ; on ne sait pas ce qui entre en 5.9 ». Sur GAS et Mover ensemble, Epic « prévoit de les faire bien marcher ensemble », **sans cible** (2025-08-06). Un utilisateur rapporte en février 2026 un retour en arrière systématique en combinant une capacité de posture et Mover (forum Epic, **cas isolé**).
- **Nous :** attributs, modificateurs et effets sont des composants de l'autorité (§4.7 de l'étude du 2026-11-18) : **un seul retour en arrière pour le mouvement et les capacités**. Aucun mécanisme de prédiction propre. **Gain visé :** supprimer la classe d'erreurs « mouvement prédit d'un côté, capacité de l'autre », que le forum d'Epic montre ouverte. À prouver par un test « solo égale deux pistes » (DEC-136).
- **Technique de test (Bevy 0.20, 2026-10-08) :** *randomisation de l'ordre* des systèmes non ordonnés, pour révéler une dépendance cachée. **Inférence :** option de test, jamais en jeu livré (DEC-172 veut le déterminisme).

### 9.4 Dialogues et quêtes
- `yarnspinner` 0.10.0 et `bevy_yarnspinner` 0.10.0 : **MIT OR Apache-2.0**, publiées le 2026-11-10. La licence n'est donc plus un obstacle à un **convertisseur facultatif** (DEC-206). Ne pas mélanger : licence des crates, licence du langage Yarn et des nouvelles offres de Yarn Spinner restent **non vérifiées**.
- Format de dialogue à nous, conditions typées (DEC-206) : inchangé.

### 9.5 Modèles d'objets et inventaire
- **BSN de Bevy 0.19** (2026-06-19) : une scène est un **correctif** ; champs optionnels (les autres prennent leur défaut) ; relations de première classe (`Inventory [ … ]`) ; fonctions de scène ; syntaxe de cache pour des instances moins chères ; `Ready` en 0.20. Pas encore de chargeur de fichiers `.bsn` officiel en 0.19.
- C'est le modèle de DEC-352 (héritage et surcharge champ par champ). **Gain pour nous :** même sémantique de correctif, mais **lue depuis un fichier**, sans compilation, rechargée par poignée à la frontière d'image. Bevy a le correctif en code, pas encore en fichier.
- Inventaire : toujours aucune source solide trouvée (étude du 2026-11-18, §4.4).

---

## 10. Bibliothèques, versions et licences (lues sur crates.io le 2026-12-18)

La colonne « Licence » est la chaîne de la crate seule. Les dépendances indirectes passent par `cargo deny`. Une licence « OR » passe si une branche est dans la liste.

| Bibliothèque | Version | Licence | Dans `deny.toml` | Remarque |
|---|---|---|:---:|---|
| `wasmtime`, `pulley-interpreter`, `wasmtime-wasi`, `wasmtime-environ` | 51.0.2 | Apache-2.0 WITH LLVM-exception | oui | une majeure par mois ; fixer la version ; surveiller les avis de sécurité |
| `cranelift-codegen` | 0.138.2 | Apache-2.0 WITH LLVM-exception | oui | |
| `wasmi` | 2.0.6 | MIT/Apache-2.0 | oui | carburant stable ; appel reprenable |
| `wit-bindgen` | 0.64.1 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | oui | |
| `wasmparser`, `wasm-encoder`, `wit-component`, `wasm-tools` | 0.264.0 / 1.264.0 | idem | oui | pour valider un module avant chargement |
| `extism` | 1.42.0 | BSD-3-Clause | oui | pas recommandé |
| `subsecond` | 0.7.10 ; 0.8.0-alpha.4 | MIT OR Apache-2.0 | oui | |
| `dioxus-cli` (`dx`) | 0.7.12 | MIT OR Apache-2.0 | oui | outil de développement |
| `hot-lib-reloader` | 0.8.2 | MIT | oui | |
| `libloading` | 0.9.1 | ISC | oui | |
| `fyrox` | 1.0.1 | MIT | oui | pour comparer |
| `stabby` | 72.1.16 | EPL-2.0 OR Apache-2.0 | oui par la branche Apache | |
| `abi_stable` | 0.11.3 (2023-10-12) | MIT/Apache-2.0 | oui | non mise à jour depuis 2 ans |
| `cargo-nextest` | 0.9.154 | Apache-2.0 OR MIT | oui | outil |
| `wild-linker` | 0.11.0 | MIT OR Apache-2.0 | oui | outil ; pas encore macOS |
| `bevy`, `bevy_ecs` | 0.20.1 | MIT OR Apache-2.0 | oui | pour comparer |
| `bevy_enhanced_input` | 0.27.2 | MIT OR Apache-2.0 | oui | inspirée de l'app de référence |
| `leafwing-input-manager`, `gilrs`, `sdl3` | 0.22.0 ; 0.11.2 ; 0.23.0 | MIT OR Apache-2.0 ; Apache-2.0/MIT ; MIT | oui | |
| `yarnspinner`, `bevy_yarnspinner` | 0.10.0 | MIT OR Apache-2.0 | oui | |
| `upsave` | 0.1.0 | MIT | oui | **publiée aujourd'hui** ; idée seulement |
| `bevy_save` | 2.0.1+4 | MIT OR Apache-2.0 | oui | idée seulement |
| `ggrs`, `bevy_ggrs` | 0.13.0 ; 0.22.0 | MIT OR Apache-2.0 | oui | retour en arrière : pour comparer |
| `minidumper`, `crash-handler`, `minidumper-child`, `crash-context` | 0.11.0 ; 0.8.1 ; 0.7.1 ; 0.8.1 | MIT OR Apache-2.0 ; MIT OR Apache-2.0 ; MIT OR Apache-2.0 ; MIT | oui | sentinelle, vidages hors processus |
| `luau0-src`, `mlua` | 0.24.1 ; 0.12.3 | MIT | oui | **non recommandés** : aucun langage embarqué (DEC-010) |
| `postcard`, `ron`, `bitcode`, `rkyv`, `serde` | 1.2.0 ; 0.12.3 ; 0.6.9 ; 0.8.18 ; 1.0.230 | MIT OR Apache-2.0 (rkyv : MIT) | oui | formats de sauvegarde : choix aux designs |
| godot-rust (crate `godot`) | 0.5.6 | **MPL-2.0** | **non** | hors liste (DEC-061) ; comparaison seulement |

---

## 11. La combinaison recommandée, et les cinq techniques qui battent Unreal

### 11.1 Les cinq techniques

| # | Technique | Gain visé contre Unreal | Source |
|---|---|---|---|
| 1 | **Mods sans état propre, instance remise à zéro à chaque appel, plafond en carburant, époque en filet, travail d'hôte facturé** | mods **rejouables et rembobinables**, rechargeables entre deux pas, sans code natif ; Unreal n'a qu'un plafond de 9 s en temps réel sur Verse | docs Wasmtime (déterminisme) ; Kalem D28 (0,02 ms d'instance, +31 % carburant, +21 % époque) ; doc Oxeon ; `001-…` §18.1 |
| 2 | **Rechargement du code sur trois systèmes par un outil libre, état gardé dans le monde, sans réinstanciation** | Live Coding est un produit fermé, Windows seulement ; chez nous Windows, Linux, macOS, plus rien à nettoyer côté pointeurs | docs.rs Subsecond ; doc Rider ; doc Epic. **Pari :** le mode multi-crates est encore en alpha. |
| 3 | **Sentinelle par système, active par défaut, avec rapport** | le détecteur d'Unreal est éteint par défaut, global, absent de l'éditeur | Bugnet 2026-11-29 (seconde main) ; Sentry ; doc mowo |
| 4 | **Sauvegarde : enveloppe, migration à la lecture pas à pas, paresseuse par cellule, squelette généré, fichiers d'or** | Unreal : écriture en place, migration laissée au jeu ; moins de code de migration à écrire | `001-…` §17 ; DataFixerUpper ; Factorio |
| 5 | **Capacités et mouvement dans un seul retour en arrière** | Mover expérimental depuis 5.4, sans date pour GAS + Mover ; pas de clés de prédiction à écrire | forum Epic, 2025-08-06 et 2026-08-25 ; `001-…` §18.3 |

### 11.2 Ce qui reste un pari à mesurer

- Que Subsecond 0.8 tienne un jeu en plusieurs crates sur macOS, Linux et Windows (ticket 6099 ouvert sous Windows MSVC).
- Que le coût d'une instance neuve par appel et par mod reste sous le bruit à 120 Hz pour 10² mods.
- Que Wasmi ou Pulley tienne un mod type en moins de la moitié d'un pas.
- Que la canonicalisation des NaN ne double pas le temps des mods à virgule flottante.
- Que les mods interprétés sur appareil (profil de développement WebAssembly) suffisent pour itérer sur iOS.
- Que le battement par système reste sous le bruit pour 10³ systèmes.
- Que la lecture d'une pile de fil depuis la sentinelle marche sur macOS arm64 sans vidage de plantage.

---

## 12. Ce que les designs doivent prévoir de plus

| Design | À prévoir | Pourquoi |
|---|---|---|
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | un mod n'a **aucun état propre** ; l'instance est neuve par appel ; le plafond « temps par pas » est un nombre de carburant (déclaré par le mod, défaut bas) ; une minuterie d'époque sert de filet et n'agit pas sur le monde | §5.3, §5.4 |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | l'hôte facture en carburant les commandes qu'un mod demande (objets créés, messages, octets copiés) | §5.5 |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | **un appel par mod et par pas**, en colonnes | §5.6 |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | versions de Wasmtime **fixées**, avis de sécurité suivis (`cargo deny` avec avis), liste de réglages (`cranelift_nan_canonicalization`, `relaxed_simd_deterministic`, `memory_init_cow`) | §5.1, §5.3 |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | validation d'un module (`wasmparser`) avant chargement : mémoires sans maximum rejetées ou bornées par `ResourceLimiter` | doc Wasmtime, déterminisme |
| `docs/specs/P7-code-de-jeu/029-script-et-code-de-jeu/006-code-de-jeu-sommaire-et-validation.md` | autorisations **par mod**, accordées une à une, lues dans le registre | §6 ; DEC-352 |
| Ordonnanceur et sentinelle | un battement atomique par système ; trois étages ; seuils en réglages ; exceptions déclarées ; **tests de panique sous LLVM** (Cranelift ne déroule pas sur macOS) | §7, §4.4 |
| `scene` et sauvegarde | enveloppe ; migration à la lecture, paresseuse par cellule ; squelette généré ; refus du futur ; fichiers d'or | §8 |
| `mecaniques-de-jeu.md` | caméra : **aucune zone d'écran** ; exemple « visée d'épaule » sans bascule automatique ; capacités et mouvement dans le même retour en arrière | §3, §9 |
| Tests | option « ordre des systèmes randomisé » ; test « solo égale deux pistes » pour capacités + mouvement ; test « mod sans état » : mêmes entrées, mêmes sorties | §9.3, §5.4 |

---

## 13. Bancs de préparation (nouveaux ou compléments)

Chaque banc vit dans `bench/`, avec machine, commande et commit. Aucun chiffre ne sort d'ici. Machine : M2 Max (macOS). Windows, Linux, Android, iOS et consoles : conçus, non mesurés (DEC-148).

| Banc | Question | Mesure |
|---|---|---|
| `prep-recharge-code` (complément) | Subsecond 0.8 tient-il notre dépôt en plusieurs crates ? | délai « modification → effet », fonction, composant ajouté, disposition changée ; crates de bibliothèque ; état gardé |
| `prep-mods-moteurs` | Pulley, Wasmi 2 et Cranelift pour un mod type | temps par pas (médiane, p99) pour 10² et 10³ entités ; taille ; instance neuve par appel ; carburant contre époque |
| `prep-mods-appel` | module de base ou composant ? | coût d'appel hôte vers invité, par lot de 1, 16, 256, 4 096 lignes |
| `prep-mods-determinisme` | NaN et SIMD canoniques coûtent-ils ? | même mod, mêmes entrées, sorties identiques bit à bit à chaque pas ; coût de la canonicalisation ; deux architectures **conçues** |
| `prep-sentinelle` | combien coûte le battement, et quel retard à la détection ? | surcoût pour 10², 10³ systèmes ; délai de détection ; lecture de pile sur macOS arm64 |
| `prep-migration-sauvegarde` | migration paresseuse par cellule : saccade ? | coût par cellule migrée ; p99 du pas ; 10⁴ cellules |
| `prep-recharge-appareil` | des systèmes en WebAssembly interprété suffisent-ils sur iOS ? | délai de poussée ; temps par pas ; **conçu** sur appareil |

---

## 14. Questions neuves pour le mainteneur

Les questions de l'étude du 2026-11-18 sont tranchées (DEC-203 à DEC-206, DEC-352). Celles-ci sont neuves.

**Q1. Le plafond « temps par pas » d'un mod se compte-t-il en instructions ou en temps réel ?**
- *Recommandé (A)* : en **carburant** (instructions). L'époque ne sert que de filet. Gain : mêmes arrêts sur serveur et client en retour arrière ; coût +31 % contre +21 % pour l'époque (Kalem, M1 Max, Wasmtime 49), rattrapable par le coût par opérateur. Source : docs.wasmtime.dev, « Deterministic Execution ».
- B : en temps réel (époque). Plus rapide, mais l'arrêt tombe à des instructions différentes selon la machine.

**Q2. Un mod garde-t-il un état propre dans sa mémoire WebAssembly ?**
- *Recommandé (A)* : **non**. Son état vit dans des composants que le jeu lui expose ; l'instance est neuve à chaque appel. Gain : retour en arrière, rejeu, sauvegarde et remplacement à chaud sans photographier la mémoire du mod ; 0,02 ms par instance (Kalem). Sources : doc Factorio ; doc Oxeon.
- B : la mémoire du mod entre dans la photo du pas. Plus libre pour l'auteur ; coût de la taille plafond à chaque pas de retour en arrière.

**Q3. L'interdit de DEC-206 (« pas de zone double ») s'étend-il à toute zone d'écran, même une seule ?**
- *Recommandé (A)* : **oui**, aucune zone d'écran de cadrage, ni zone morte ni zone douce. Gain : hors de la revendication 1 de US 11,508,116 B2 (zone douce seule, vitesse selon la distance), par une autre voie. Source : Google Patents, page lue le 2026-12-18.
- B : autoriser une zone morte, après lecture par le conseil des quatre brevets de la famille (un n'a pas pu être lu).

**Q4. Quel interpréteur pour les mods sous Apple, iOS et consoles : Pulley, Wasmi 2 ou le choix d'un banc ?**
- *Recommandé (A)* : **décider après le banc** `prep-mods-moteurs` ; défaut actuel : Pulley (dossier de `030-…`). Retenir Wasmi si le banc le donne 2 fois plus rapide et si l'interface n'exige pas les composants. Gain visé : environ 2,4 fois sur CoreMark (4 286 contre 1 786, M2 Pro, Wasmi 2.0.0-beta.10 contre Wasmtime 46 ; dépôt `wasm-coremark-rs`).
- B : rester sur Pulley seul (un seul moteur à maintenir).

**Q5. Interface des mods : composants (WIT) ou modules de base avec une interface binaire à nous ?**
- *Recommandé (A)* : **composants WIT**, un appel par mod et par pas, en colonnes. Gain « moins de code » : liaisons Rust générées (`wit-bindgen` 0.64.1), version d'interface dans le fichier ; coût d'entrée de 55 à 670 ns selon la mesure, sans effet à un appel par pas. Sources : PR 10643 de Wasmtime ; liste Zulip, 2026-08-25.
- B : modules de base (27 ns par appel) et notre interface binaire : plus rapide, mais le code de liaison est à nous, des deux côtés.

**Q6. Les migrations de sauvegarde : tout à la main ou squelette généré ?**
- *Recommandé (A)* : **squelette généré** (types gelés de la version précédente, produits par un outil du dépôt à partir de la réflexion des types), corps écrit à la main, fichier d'or par version. Gain « moins de code » : plus de copies de types à écrire ; inspiré de `upsave` (MIT, 0.1.0, trop jeune pour dépendre) et de DataFixerUpper (MIT, schémas par version).
- B : tout à la main, avec les pas de `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` : un outil de moins à maintenir.

**Q7. Un profil de développement où des systèmes du projet tournent en WebAssembly interprété sur appareil (iOS, consoles) ?**
- *Recommandé (A)* : **oui, comme essai** derrière le banc `prep-recharge-appareil`. Gain : itérer sur appareil, où le correctif natif est impossible (Subsecond : iOS appareil non pris en charge, signature) ; Unity livre un interpréteur pour cela, limité à un sous-ensemble de C# (blog Unity, 2026-10-22) ; nous, du Rust complet, mais limité à l'API des mods. **Inférence.**
- B : sur appareil, seules les données se rechargent (DEC-203) : aucun code à maintenir.

---

## 15. Ce qui n'est pas vérifié

- **Brevets :** US 11,468,626 B2 non lu (page sans réponse). Les statuts et fins viennent de Google, qui les donne pour des suppositions. Les familles de Sony et US 9,700,796 : revendications non lues. Rien trouvé sur les modificateurs d'effets : une recherche ne prouve pas l'absence. Aucun avis juridique.
- **Subsecond 0.8 :** seulement des tickets et des notes de version ; aucun essai chez nous. Le correctif de Bevy 0.20 : non lu.
- **Wasmtime :** les chiffres d'appel (27, 55 à 62, 670 ns) viennent d'un PR de 2025 et d'un fil de 2026, **matériels différents ou non donnés** ; ne pas les additionner. Pulley et appels asynchrones : propos de seconde main. Wasmi 2 et modèle de composants : non lu.
- **Kalem (D28) et `wasm-coremark-rs` :** projets tiers, charges très différentes d'un mod de jeu. CoreMark ne mesure pas un appel hôte.
- **Canonicalisation des NaN « environ 2 fois » :** doc d'une crate tierce, non reproduite.
- **Rust cible `wasm32-wasip3` :** wasi.dev la dit « niveau 3, nuit » ; la doc du Component Model annonce la stable avec Rust 1.100 (2026-11-12). Je n'ai pas tranché.
- **Détecteur d'Unreal :** défaut `HangDuration = 0` relevé dans un billet tiers (sources 5.3 et 5.4), pas dans la doc d'Epic. Aucune lecture du source d'Unreal 5.8 ici.
- **Capture de pile d'un autre fil :** crates candidates non essayées ; leur tenue sur macOS arm64 hors plantage : non vérifiée.
- **Licences :** `wasvy`, SDL3 lui-même, langage Yarn : non lues. Les chaînes de crates ne couvrent pas les dépendances indirectes.
- **Unity MethodReload :** paquet expérimental ; son coût d'exécution n'est pas donné ; « 17,6 s → 1,6 s » est un chiffre de vendeur.
- **Inventaire, quêtes, dialogues :** aucune source nouvelle solide.
- **Règle 2.5.2 d'Apple :** toujours non lue dans le texte officiel (dossier de `023-…`).
- **Budget :** 33 recherches ; ce que je n'ai pas cherché : coût mesuré de `panic=unwind` (le banc `prep-panne-systeme` existe), Roblox Luau en détail natif, Xbox et PlayStation (sous accord de confidentialité).
