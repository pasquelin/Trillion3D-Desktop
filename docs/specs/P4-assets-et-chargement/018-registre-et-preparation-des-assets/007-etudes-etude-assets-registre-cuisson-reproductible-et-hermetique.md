# Étude du registre et de la préparation des assets — partie 5/5 : cuisson reproductible octet pour octet et hermétique
Index : [002-etudes-etude-assets-registre.md](002-etudes-etude-assets-registre.md)

Date de l'état de l'art : 2026-12-18. Marques : **[Dn]** source (liste en fin de partie) ; **[I]** inférence ; **[NV]** non vérifié. Aucun chiffre ne vient d'une mesure de notre moteur.

Cette partie prolonge T-IO-4 (« cuisson hermétique vérifiée… résultat identique sur ARM et x86-64 ») et EX-13 de `001-etude-reference.md`. 017 §2.2 pose la recommandation. Cette partie dit **comment** l'obtenir et **comment le prouver**, sources à l'appui.

---

## 1. Pourquoi c'est la clé de tout le reste

Un cache partagé, une cuisson incrémentale sûre, une coupure précoce : tout repose sur une règle. **Mêmes entrées, mêmes octets de sortie.**

- Si les octets varient, la **coupure précoce** échoue : un asset recuit rend une sortie « différente » ; ses dépendants sont recuits pour rien.
- Si les octets varient d'une machine à l'autre, le **cache d'équipe** sert des sorties qui diffèrent selon qui les a produites.
- Si une entrée manque dans la clé, le cache sert un résultat **périmé** : c'est le risque qui fait qu'Epic interdit l'incrémental pour la livraison (partie 004, §1.2).

Unity le dit ainsi : un cache « ne vaut que si la valeur substituée est celle que **n'importe quelle machine** aurait calculée ». Il désactive le cache de résultats d'import par défaut dans les nouveaux projets, à cause des dépendances non enregistrées, des post-processeurs libres et des « écarts de calcul flottant ». [D1]

---

## 2. D'où viennent les différences

| Cause | Exemple | Qui l'a constatée |
|---|---|---|
| Dates | un outil écrit l'heure de build dans la sortie | Nix : cause la plus fréquente [D2] ; sccache : `__DATE__` [D3] |
| Chemins | un chemin absolu dans une sortie ou dans la clé | sccache : racines de dépôt à retirer [D3] |
| Ordre | itération d'une table de hachage, ordre de listage d'un dossier | principe général [I] |
| Parallélisme | une somme flottante dont l'ordre dépend du nombre de fils | Unity : « écarts de calcul flottant », « ordre en parallèle » [D1] |
| Instructions | FMA (multiplication-addition fusionnée), `rcp`/`rsqrt` approchés | Box2D [D4] ; bc7e évite `rcp`/`rsqrt` [D5] |
| Bibliothèque mathématique | `sin`, `cos` de la plateforme | doc de Rust ; mesure : 6,5 % de différences au dernier bit entre deux bibliothèques sur 900 000 appels [D4] |
| Version d'un codec | zstd change sa sortie d'une version à l'autre | manuel de zstd [D6] |
| Largeur de pointeur | 32 contre 64 bits | manuel de zstd [D6] |
| Instructions vectorielles disponibles | SSE ou NEON présent ou non | zstd (corrigé en 2025-02) [D6] |
| Octets de remplissage | structures écrites avec du vide non initialisé | principe général [I] |

---

## 3. Ce qui est garanti, par composant

### 3.1 Rust

- `+`, `-`, `*`, `/` et `sqrt` sur `f32` et `f64` donnent les **mêmes bits** sur toutes les plateformes qui suivent IEEE 754 (x86-64 avec SSE2, aarch64, wasm32). Rust **ne fusionne jamais** en FMA de lui-même et ne réordonne pas les opérations sans option explicite. `mul_add` est « le résultat exact arrondi » et ne changera pas. [D4]
- **`sin`, `cos`, `exp`, `pow`, etc. : précision « non déterministe »**, selon la doc standard : elle varie selon la plateforme, la version de Rust, et même d'un appel à l'autre dans la même exécution. [D4]
- Réponse documentée par des projets de simulation : une bibliothèque mathématique **en Rust pur** (`libm`) et des fonctions écrites sans FMA donnent les mêmes bits sur macOS ARM, Linux x86 et ARM, Windows et wasm32, **testés en intégration continue**. [D4]
- **Pour nous [I]** : un cuiseur qui calcule avec des transcendantes n'emploie que `libm` (Rust pur) ou des tables ; la règle de lint `disallowed-methods` interdit `f32::sin` & co. dans les crates de cuiseurs.

### 3.2 zstd

Le manuel de zstd (chapitre « Determinism ») dit [D6] :
- **Décompression** : toujours le même résultat (norme RFC 8878).
- **Compression** : déterministe **pour une même version et les mêmes paramètres**, quels que soient le processeur, les instructions vectorielles, le système, le compilateur, le **nombre de fils de travail** (tout `nbWorkers ≥ 1` donne le même résultat) et l'ordonnancement.
- **Limites** : la version change la sortie, même entre deux correctifs ; la **taille source annoncée** change les paramètres ; **un fil (`nbWorkers = 0`) et plusieurs fils donnent des sorties différentes** ; 32 bits et 64 bits ne sont pas garantis identiques ; le flux dépend de la suite d'appels ; les dictionnaires et préfixes demandent une option (`deterministicRefPrefix`).
- Un test d'un tiers confirme : 1, 2, 8 fils donnent les mêmes octets ; 0 et ≥ 1 diffèrent. [D6]

**Pour nous [I].** On fige la **version de zstd** dans la clé (version de la crate + niveau + `nbWorkers` fixé). Une mise à jour de zstd **change toutes les clés** et recuit tout ; c'est voulu et l'outil le dit. Le **nombre de fils ne doit pas entrer dans la clé**, mais il faut employer `nbWorkers ≥ 1` partout.

### 3.3 Encodeurs de textures

- **astc-encoder** : build normal **invariant** : « même révision git, résultats identiques à l'octet pour tous les compilateurs et architectures ». Option `ASTCENC_INVARIANCE=OFF` lève la garantie. [D7]
- **bc7e** : pas de `rcp`/`rsqrt` ; une correction de déterminisme figure dans `bc7enc_rdo`. [D5]
- **Basis Universal** : déterministe en multifil, mais « beaucoup de flottants » optimisés différemment par compilateur. Conseil des auteurs pour une identité **complète** : build **WebAssembly à un fil** avec Wasmtime. [D7]
- **`texture-compressor`** (Rust) : « déterministe pour une entrée et des réglages donnés ». [D8]
- Un portage Rust de l'encodeur ASTC pose les règles : pas de table de hachage, pas d'aléa, pas d'heure, pas de FMA ; k-means avec graines fixes ; départage des égalités par un ordre total ; **hachages figés testés** sur x86-64, aarch64 et wasm32. [D8]

### 3.4 WebAssembly

Wasmtime documente la configuration d'une exécution **déterministe** [D9] :
1. Ne donner au module **aucune fonction d'hôte non déterministe** (horloge, système de fichiers libre, hasard).
2. **Canoniser les NaN** (option `cranelift_nan_canonicalization`, éteinte par défaut ; surcoût sur les opérations flottantes).
3. **Interdire le SIMD « relaxed »**, qui n'est pas identique entre architectures.

La norme WebAssembly laisse non déterministes le **signe** et la **charge utile** d'un NaN issu d'une opération. [D9] Les entiers et les flottants ordinaires, eux, sont définis par la norme.

---

## 4. L'hermétisme par construction : des poignées, pas des chemins

Un cuiseur est **hermétique** s'il ne lit que ce qu'on lui a donné. Trois façons d'y arriver.

### 4.1 Observer (traçage)

- Far Cry 5 **intercepte les appels de fichiers** de Windows pour voir ce que lit un traitement tiers. [M9, partie 004]
- Rattle et Riker tracent les fichiers lus et écrits ; ils signalent un « danger » (lecture d'un fichier produit plus tard). Riker modélise aussi dossiers, liens et inodes. [D10, partie 003 §8]
- Coût : dépend de la plateforme. Aucune source lue ce jour ne décrit un traceur simple et sans privilège sur macOS : **[NV]**.

### 4.2 Contenir (sandbox)

Les bacs à sable d'OS (espaces de noms de Linux, `sandbox-exec` de macOS) existent, mais sont propres à chaque plateforme ; leur état sur macOS n'a pas été relu : **[NV]**.

### 4.3 Ne jamais donner l'accès (capacités)

**`cap-std`** (Bytecode Alliance ; licence **Apache-2.0 avec exception LLVM, ou Apache-2.0, ou MIT** ; version 4.0.3) est un remplaçant de `std::fs` « à capacités ». Pour ouvrir un fichier, il faut une poignée `Dir` du dossier qui le contient. Un chemin qui **sort** du dossier (`..`, lien symbolique, chemin absolu) est refusé (`PermissionDenied`). Le seul moyen d'obtenir une poignée par chemin est une fonction marquée `ambient_authority()`, que l'on peut chercher par `grep` dans le code. [D11]

**Limite explicite des auteurs** : `cap-std` **n'est pas un bac à sable** pour du code Rust hostile. Du code avec `unsafe` ou qui appelle `std::fs` peut passer. Il sert à **déclarer l'intention** et à se protéger des noms de chemins malveillants. [D11]

**WASI** a un modèle voisin : les dossiers sont **préouverts** par l'hôte et le module ne voit rien d'autre. Wasmtime l'implémente avec `cap-primitives`. Mais le standard déclare que le déterminisme du système de fichiers n'est **pas un objectif**. [D9, D11]

**Pour nous [I].** Combinaison proposée :
1. Un cuiseur est une **fonction** qui reçoit un objet `Entrées` (octets déjà lus, empreintes, poignées `Dir` en lecture seule sur des dossiers déclarés) et rend un objet `Sorties`.
2. Les crates de cuiseurs n'emploient **ni `std::fs`, ni `std::time`, ni `std::env`** : un lint de CI le fait respecter (`disallowed-methods` et `disallowed-types`). L'appel à `ambient_authority()` n'existe **que** dans le démon de cuisson.
3. Une dépendance **découverte** pendant la cuisson (une texture citée par un glTF) passe par l'objet `Entrées` : elle est **enregistrée** dans la trace de l'asset.
4. Les bibliothèques **C/C++** (voie WebAssembly, partie 005 §5) n'ont accès qu'à la mémoire que l'on passe.

Cette combinaison est **vérifiée à la compilation et par lint**, pas observée à l'exécution : elle ne dépend d'aucune plateforme. Elle n'arrête pas un `unsafe` : le code des cuiseurs reste sans `unsafe` (règle du dépôt), donc le lint suffit.

---

## 5. Le protocole de vérification

Un système qui dit « identique à l'octet » doit le **prouver** chaque nuit. Nix, avec un bac à sable strict, mesure **93 %** en 2024 et **96,59 %** sur son image minimale : le bac à sable ne suffit pas. [D2]

**Protocole proposé [I]** pour `t3dd_cook` (mode « vérifié »), à jouer en intégration continue :

1. **Double cuisson** : chaque action d'un échantillon est exécutée **deux fois** : une fois avec 1 fil, une fois avec N ; dans deux dossiers de travail de noms différents ; à des moments différents.
2. **Comparaison** : octet pour octet, par empreinte de sortie. Une différence est une **erreur nommée** (quel cuiseur, quelle entrée, premier octet différent).
3. **Matrice de plateformes** : même cuisson sur **ARM** (macOS) et **x86-64** (Linux ou Windows). C'est T-IO-4. Les sorties du **même cuiseur** doivent être identiques ; sinon le cuiseur est classé « tolérant » (§6).
4. **Rapport** : le **taux d'identité par type d'asset** est publié, comme le fait Nix. Un taux < 100 % n'est pas une panne : c'est un **état connu** que l'on réduit.
5. **Sauts incrémentaux vérifiés** : un échantillon des paquets **sautés** est recuit pour vérifier que la sortie du cache est celle qu'on aurait produite. Epic offre déjà `-IncrementalValidate`. [M2, partie 004]

Cet échantillon peut être **tout** quand le projet est petit, et une fraction quand il est grand ; le choix est un réglage.

---

## 6. Deux classes de cuiseurs

Unity distingue un « non-déterminisme bénin » : le résultat est **correct mais pas identique** (ordre en parallèle, dérive numérique). [D1] Un moteur honnête doit le dire.

**Proposition [I].** Chaque cuiseur déclare une **classe de déterminisme** :

| Classe | Définition | Cache partagé | Coupure précoce |
|---|---|:---:|:---:|
| **Identique** | mêmes octets sur toute plateforme (testé) | oui | oui |
| **Tolérant** | résultat correct, octets variables (déclaré, avec raison) | **local seulement** | par comparaison tolérante (à définir) ou désactivée |

Raison : une clé de cache partagée qui porte des octets différents selon la machine casse la coupure précoce et rend les rapports de diffusion non reproductibles. Cette séparation est celle de la théorie : une trace constructive peut garder **plusieurs valeurs** par clé quand l'outil n'est pas déterministe, mais on perd alors l'unicité de la sortie (Mokhov et al., §8.3, cité par la partie 003). [D12]

La classe « identique » est le **but** pour tous les cuiseurs écrits par nous. La classe « tolérant » est un **état d'attente** (par exemple, un encodeur natif non invariant), jamais un état final.

---

## 7. Ce que la reproductibilité permet d'offrir

1. **Incrémental permis pour la livraison.** Epic l'interdit parce que 0,1 % de risque de donnée périmée est trop. Si la clé est complète **par construction** (§4.3), si le protocole §5 passe, et si les cuiseurs sont de classe « identique », le risque d'une sortie périmée est celui d'un défaut de code, et le **mode vérifié** le détecte. C'est un pari à mesurer, et une **décision** pour le mainteneur (partie 002, question Q2).
2. **Cache d'équipe de confiance.** Un serveur qui ne fait qu'enregistrer des sorties **identiques** peut être rempli **par la CI seule** (T-IO-5) et lu par tous. Un client malveillant ne peut pas empoisonner le cache sans que la double cuisson le voie ; un **contrôle de signature** de la CI complète la protection : **[NV]** pour le détail d'implémentation, aucune source lue ce jour.
3. **Diagnostic « pourquoi cette cuisson ? »** : puisque la clé est une somme d'entrées connues, l'outil peut dire **quelle entrée** a changé (Epic a `-CookIncrementallyModifiedDiagnostics`). [M2]
4. **Bisection de régressions de cuisson** : retrouver le premier commit qui change une sortie.

---

## 8. Ce qui est à la mode et ne convient pas

- **Tout en virgule fixe pour gagner l'identité** : plus lent et plus dur à écrire, inutile si l'on évite FMA et `libm` de plateforme (Box2D et d'autres le montrent). [D4]
- **Compiler avec `-ffast-math`** : détruit l'identité. [D4]
- **Compter sur le bac à sable de Nix ou de Bazel** : ne suffit pas (§5). [D2]
- **Tracer toutes les lectures de fichier sous macOS** : non établi (§4.1).
- **Considérer `cap-std` comme une barrière de sécurité** : ses auteurs disent que non. [D11]

---

## 9. Comment battre Unreal (cette partie)

| Technique | Ce qu'Unreal fait [source] | Gain visé | Pari ? |
|---|---|---|---|
| Hermétisme par poignées, vérifié par lint et double cuisson | dépendances captées par réflexion + déclarées à la main ; détecteur de « dépendances cachées » hors défaut (001, flux 2 points 4 et 6) | aucune recuisson « par prudence » ; classes du projet sautables dès le départ | oui |
| Classe de déterminisme déclarée | non relevé | cache partagé seulement pour les sorties identiques | non |
| Taux d'identité publié par type d'asset | `-IncrementalValidate` pour les sauts [M2] | rapport permanent, ARM contre x86 | oui |
| Incrémental permis pour la livraison sous vérification | à ne pas employer pour la livraison [M1] | tout le gain de la cuisson incrémentale jusqu'à la livraison | oui, demande décision |
| Encodeurs invariants (astcenc, bc7e) ou WebAssembly canonisé | Oodle Texture, propriétaire ; son déterminisme entre plateformes n'est pas relevé | cache valable entre ARM et x86 | oui |

---

## 10. Sources

Lues le 2026-12-18, sauf mention.

- [D1] Unity, « Unity Accelerator caching behavior » (7000.0), https://docs.unity.com/en-us/engine/7000.0/manual/assets-and-media/importing-caching-assets/accelerator-caching ; dépôt `unity-cache-server` (stabilité de l'import), https://github.com/Unity-Technologies/unity-cache-server
- [D2] J. Malka, S. Zacchiroli, T. Zimmermann, 2026-05-22 (partie 003, [B11]) ; suivi NixOS (partie 003, [B12]) ; S. Zacchiroli et al., « Does Functional Package Management Enable Reproducible Builds at Scale? Yes. », arXiv, 2025-05-07, https://arxiv.org/html/2501.15919
- [D3] sccache, notes de version (partie 003, [B10]).
- [D4] Rust, `f64` et `f32` (docs standard), https://doc.rust-lang.org/std/primitive.f64.html ; recherche « OpenDrone determinism » (cite le RFC 3514 et la référence LLVM ; Rust 1.99.0 ; 2026-10-03), https://github.com/BartoszSolkaBD/OpenDrone/blob/main/docs/research/determinism.md ; `phyz`, « determinism.md », https://github.com/ecto/phyz/blob/main/docs/determinism.md ; Box2D, « Determinism », 2024-08-27, https://box2d.org/posts/2024/08/determinism ; crate `alice_det_math`, https://docs.rs/alice-det-math
- [D5] `BinomialLLC/bc7e` et `richgel999/bc7enc_rdo` (partie 005, [T3]).
- [D6] Manuel de zstd, chapitre « Determinism », https://github.com/meta/zstd/blob/dev/doc/zstd_manual.html ; tickets #999 (2018), #2079 (2020), #4099 (corrigé le 2025-02-14), https://github.com/facebook/zstd/issues/999 ; https://github.com/meta/zstd/issues/2079 ; https://github.com/facebook/zstd/issues/4099 ; essai de fils, https://variably-constant.github.io/Zstd/docs/how-to/how-to-choose-a-level-and-threads
- [D7] astc-encoder `Building.md` ; Basis Universal « ASTC and XUASTC LDR Usage Guide » (partie 005, [T5, T7]).
- [D8] Crate `texture-compressor`, `rusty_dds` « astc.md » (plan d'encodeur déterministe), https://docs.rs/texture-compressor/latest/texture_compressor ; https://github.com/Remade-With-Rust/rusty_dds/blob/master/docs/plans/astc.md
- [D9] Wasmtime, « Deterministic Execution », https://docs.wasmtime.dev/examples-deterministic-wasm-execution.html ; `Config::cranelift_nan_canonicalization`, https://docs.wasmtime.dev/api/wasmtime/struct.Config.html ; WebAssembly/design#1463 (NaN), https://github.com/WebAssembly/design/issues/1463 ; WASI « Capabilities », https://github.com/WebAssembly/WASI/blob/main/docs/Capabilities.md ; WASI filesystem, https://github.com/WebAssembly/wasi-filesystem ; Wasmtime « Security », https://docs.wasmtime.dev/security
- [D10] S. Spall et al. (partie 003, [B15]) ; Riker, USENIX ATC 2022, https://par.nsf.gov/servlets/purl/10428535
- [D11] Bytecode Alliance, `cap-std` (README ; crates.io 4.0.3 ; licence), https://github.com/bytecodealliance/cap-std ; https://crates.io/crates/cap-std ; billet de l'auteur, 2021-06-14, https://blog.sunfishcode.online/introducing-cap-std
- [D12] Mokhov et al. (partie 003, [B1]).
- [M2, M9] Voir la partie 004.
