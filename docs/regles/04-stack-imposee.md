# Stack imposée

> Autorité : `docs/regles/00-brief.md`, amendé par les décisions DEC-005, DEC-010, DEC-019,
> DEC-023, DEC-026, DEC-027, DEC-040, DEC-061, DEC-064, DEC-072, DEC-102, DEC-122, DEC-123,
> DEC-153, DEC-175 et DEC-185 (cherche leur numéro dans `docs/specs`).
> Tout écart demande une **justification chiffrée** dans un doc de design.

## Langage

**Tout est écrit en Rust** : le moteur, l'éditeur, les outils, et les jeux créés avec le
moteur (DEC-010).

- Aucun script visuel, aucun graphe de logique.
- Un graphe de matière est admis (DEC-052) : il décrit l'apparence d'une surface, en
  données, et se compile en shader à la préparation des assets.
- Aucun C++ dans les projets, ni côté moteur ni côté jeu.
- Exceptions accordées par le mainteneur : le module Jolt de la physique, partagé avec le web (DEC-296) ; les encodeurs C et C++ des textures, derrière un pont natif dans une crate-frontière (DEC-332) ; une couche minuscule en Swift et en Kotlin pour les achats intégrés et les paquets hébergés des boutiques, appelée par une crate-frontière (DEC-366) ; le C tiers compilé par `cc` dans une crate-frontière : `mimalloc` et `blake3` (DEC-233), `zstd` (DEC-344).
- Les shaders s'écrivent en Slang ou en Rust, au choix, par un réglage (DEC-026). Slang
  est le seul langage de shader admis hors de Rust (DEC-031) ; les autres exceptions sont dans la liste ci-dessus.
- Les bibliothèques tierces imposées par le brief restent ce qu'elles sont (meshoptimizer,
  Slang, mimalloc, Tracy sont écrits en C ou C++) : on les utilise par bindings, on n'écrit pas de C++ nous-mêmes.
- Le seul script de lancement du dépôt est en bash : `tools/check.sh` (DEC-100, DEC-224),
  un lanceur sans logique ; le contrôle de conformité est en Rust (`tools/conformity`,
  commande `dev.conformity.check`, lot `core-LT4`). La logique du banc de temps de build est portée dans
  `cargo xtask` en P1 (lot `core-LT2`), et `bench/temps-de-build/measure.sh` est retiré ;
  depuis le lot `core-LT3`, chaque outil de `cargo xtask` est une commande du domaine `dev`
  (`cargo xtask call dev.build_time.run_series`, par exemple), et l'étape `bench` de
  `tools/check.sh` appelle `dev.bench.check`. Aucun autre outil ne s'écrit hors de Rust.

## Dépendances imposées

Versions relevées sur crates.io le 2026-11-16, à titre de point de départ. Le design de
chaque chantier confirme la version, la licence et l'adéquation avant usage. Les versions
sont centralisées dans le `Cargo.toml` racine (`[workspace.dependencies]`).

| Domaine | Imposé par le brief | Crate (version relevée) | Licence relevée | Chantier |
|---------|---------------------|-------------------------|-----------------|:---:|
| Maths | glam | `glam` 0.34, derrière la crate commune `t3dd_math` : aucune autre crate n'en dépend directement (DEC-072). Le cœur prend, calcul par calcul, la forme la plus rapide mesurée : glam en général, `wide` où il gagne hors du bruit (DEC-122, DEC-123) ; la bibliothèque de maths de Trillion3D n'est pas versée, ses méthodes qui gagnent sont réécrites chez nous (DEC-122) | MIT OR Apache-2.0 pour glam | P1 |
| Fenêtrage | winit | `winit` 0.30 (ligne stable ; 0.31 en bêta à cette date) | Apache-2.0 | P2 |
| Manettes | gilrs | `gilrs` 0.11 | Apache-2.0 / MIT | P2 |
| Entrées brutes | natives par OS si winit ne suffit pas | à trancher en P2 | — | P2 |
| Couche GPU, Metal | objc2-metal | `objc2-metal` 0.3 | Zlib OR Apache-2.0 OR MIT | P2 |
| Couche GPU, Vulkan | ash | `ash` 0.38 | MIT OR Apache-2.0 | P2 |
| Couche GPU, D3D12 | windows-rs | `windows` 0.62 | MIT OR Apache-2.0 | P2 |
| Backend de compatibilité / web | wgpu, jamais comme socle | `wgpu` 30 | MIT OR Apache-2.0 | après P3 |
| Shaders | Slang | `shader-slang` 0.1 (bindings ; compilateur Slang en amont) | MIT OR Apache-2.0 ; licence du compilateur à vérifier en P2 | P2 |
| Shaders en Rust | ajout du mainteneur (DEC-026) | outillage de compilation de Rust vers shader : crate, version et chemin vers Metal à établir en P2 | à vérifier en P2 | P2 |
| Géométrie | meshoptimizer | `meshopt` 0.7 | MIT OR Apache-2.0 | P3 |
| Textures | KTX2 + Basis Universal | `ktx2` 0.5, `basis-universal` 0.3 | Apache-2.0 ; MIT OR Apache-2.0 | P4 |
| Import | gltf | `gltf` 1.4 | MIT OR Apache-2.0 | P4 |
| Physique | Jolt via bindings, sur l'ordonnanceur du moteur | **imposé** : la bibliothèque Trillion3D-Physics, le module Jolt partagé avec le moteur web (DEC-296, DEC-346) ; le banc `prep-physique-moteurs` donne ses chiffres dans notre moteur, avec d'autres bibliothèques en repère, il ne choisit pas (DEC-175 lu sous DEC-296 et DEC-346) ; les ponts Rust actuels de Jolt ne sont pas repris ; détail : `docs/specs/P5-physique/027-physique/` | MIT | P5 |
| Audio | kira ; le mainteneur écarte FMOD et Wwise pour la première version (DEC-023) | **mélangeur écrit par nous sur `cpal`, sans son option `realtime`** (DEC-185, qui tranche DEC-064) : kira et Firewheel tirent `triple_buffer` (MPL-2.0) et `cpal` `realtime` tire `audio_thread_priority` (MPL-2.0), refusées par DEC-061 ; on reprend leurs idées, pas leur code ; files sans attente `rtrb` entre le jeu et le fil audio | MIT OR Apache-2.0 (`cpal`, `rtrb`) | P6b |
| Interface en jeu | aucune dépendance imposée : système à nous (DEC-025, DEC-030) | — | — | P3b |
| Sérialisation runtime | rkyv | `rkyv` 0.8 | MIT | P1, P4 |
| Sérialisation outils et configs | serde | `serde` 1 | MIT OR Apache-2.0 | P0 |
| Code de jeu isolé | wasmtime | `wasmtime` 50 (ligne stable ; 51 en version candidate à cette date) | Apache-2.0 WITH LLVM-exception | P7 |
| Allocateur global | mimalloc | `mimalloc` 0.1 (à la dernière 3.x, DEC-154) ; sur téléphone et tablette, le jeu livré prend l'allocateur du système (DEC-153), choix par cible, réglable | MIT | P1 |
| Arènas | bumpalo | `bumpalo` 3 | MIT OR Apache-2.0 | P1 |
| SIMD | `core::arch` / wide | `wide` 1 | Zlib OR Apache-2.0 OR MIT | P1 |
| Profilage | Tracy, CPU et GPU, dès le premier commit | `tracy-client` 0.19 | MIT / Apache-2.0 | P0 |
| Interface de l'éditeur | le brief imposait egui + egui_dock ; **remplacés** par le système d'interface du moteur (DEC-040), dans le style de Trillion3D (DEC-019) | aucune : `t3dd_ui` | — | P3b, P8 |
| Mise en forme du texte | ajout : écritures complexes et de droite à gauche, pour l'éditeur et les jeux | pile de texte Parley : Fontique, HarfRust, Skrifa, ICU4X (T-UI-3, DEC-192) ; licence de la liste blanche | à vérifier en P3b | P3b |
| Menus natifs | muda | `muda` 0.21 | Apache-2.0 OR MIT | P3b |
| Dialogues natifs | le brief imposait rfd ; **remplacé** par des appels directs du système, sur les trois systèmes (mainteneur, 2026-12-24) : `rfd` ne sait pas fermer une boîte par commande | aucune : `t3dd_system_ui`. L'éditeur prend les mêmes boîtes (`ProgramBoxes`, spec 406) : `rfd` est retiré du dépôt | — | P2, P3b |
| Bureau Linux | ajout : D-Bus et X11, pour l'en-tête des fenêtres et les demandes au bureau | `zbus` 6.10.0 (MIT), `x11rb` 0.13 (MIT OR Apache-2.0) | MIT, Apache-2.0 | P2 |
| Portail du bureau Linux | ajout : boîtes de fichiers et notifications de Linux (specs 406 et 405, « Choix du mainteneur ») | `ashpd` 0.14.3 | MIT | P2 |
| Registre de Windows | ajout : inscrire le nom du programme pour ses notifications (spec 405, « Choix du mainteneur ») | `windows-registry` 0.100.0 | MIT OR Apache-2.0 | P2 |
| Notifications de macOS | ajout : liaison du centre de notifications, dans `t3dd_metal_bridge` (spec 405, « Choix du mainteneur ») | `objc2-user-notifications` 0.3.2 | Zlib OR Apache-2.0 OR MIT | P2 |
| Coupe d'un texte | ajout : couper un texte trop long entre deux caractères vus (spec 405, précision 41) ; accord du mainteneur le 2026-12-27 ; `winit` la tire déjà | `unicode-segmentation` 1 | MIT OR Apache-2.0 | P2 |
| Transport réseau | QUIC (quinn) ou UDP maison | `quinn` 0.11, sans son option `platform-verifier`, qui tire une dépendance sous CDLA-Permissive-2.0 (DEC-061) | MIT OR Apache-2.0 | P9 |

### wasmtime après DEC-010

Le brief prévoyait un script sandboxé et un graphe visuel compilés vers WASM. Le graphe
visuel est abandonné. wasmtime reste dans la stack pour une seule raison possible :
exécuter du **code de jeu Rust compilé vers WASM**, isolé et rechargeable. Le choix est fait
(T-JEU-1, DEC-203) : le code Rust se recharge sur le poste de développement, le code non
fiable et les mods tournent en WASM, et le jeu livré est statique.

Le web ajoute une raison (DEC-041) : pour l'export par Trillion3D, la logique de jeu est
compilée en WebAssembly et exécutée par le navigateur. L'interface entre le jeu et le
moteur doit donc exister des deux côtés. L'outil qui génère le pont vers la page est
`wasm-bindgen` (T-WEB-10, DEC-212).

## Dépendances ajoutées par la règle n°3

| Besoin | Crate (version relevée) | Licence relevée | Chantier |
|--------|-------------------------|-----------------|:---:|
| Serveur MCP | `rmcp` 3 (SDK Rust du protocole) | Apache-2.0 | P1 |
| Manuel et appels UTCP | génération directe du manuel à partir du registre. `rs-utcp` 0.3 est **écartée** (DEC-061) : elle dépend obligatoirement d'un interpréteur de script dont une dépendance est sous MPL-2.0 | — | P1 |
| Terminal | `clap` 4 | MIT OR Apache-2.0 | P1 |
| Schémas | `schemars` 1 | MIT | P1 |

À confirmer dans `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`.

### Les maths : une crate commune, la forme la plus rapide mesurée (DEC-072, DEC-122)

Toutes les maths du moteur passent par `t3dd_math` : vecteurs, matrices, quaternions,
positions du monde en `f64`, volumes englobants, rayons, courbes de couleur, suites à
graine. Les autres crates ne dépendent d'aucune bibliothèque de maths : ainsi le choix
de ce qu'il y a dessous se fait une fois, par la mesure, et se change sans toucher au
reste.

| Forme | Ce qui est établi | Retenue pour |
|-------|------------------------------------------|---------------|
| `glam` | imposée par le brief ; types `f32` et `f64` ; voies SIMD | le cas général (DEC-122) |
| `wide` | lots de calcul par paquets | toute série où il est plus rapide que glam hors du bruit de DEC-103, même sous 1,5 fois (DEC-123) ; nos types cachent la forme par paquets au reste du moteur |
| nos méthodes, réécrites d'après la bibliothèque de maths de Trillion3D | la bibliothèque n'est pas versée dans le dépôt (DEC-122) ; sous nos noms et sur nos types, seulement pour les calculs où elle gagne hors du bruit (rotation d'un vecteur, rayon contre boîte, champ de la caméra, normalisation) (DEC-071) | ces calculs ; `ultraviolet` reste écarté ; `scalar::acos` et `scalar::trig` n'entrent pas |

L'égalité au bit près des résultats avec le moteur web n'est pas un critère du cœur : elle
se traite à l'export (DEC-122 (4)).

Le choix se fait calcul par calcul, sur les trois critères de DEC-102 (« Ajouter ou changer une dépendance »,
point 5) : ce que chaque candidate sait faire face à ce dont le moteur aura besoin, sa
vitesse, et la liberté d'en changer. Pour la vitesse,
`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` les fait mesurer sur la machine de mesure, boucle chaude par boucle chaude,
par un banc préparatoire (`docs/regles/03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la porte ») : il
compare les formes, sans code du moteur. Le design écrit laquelle sert où. Le
SIMD portable (`wide`) passe lui aussi par `t3dd_math` : les lots de calcul vectorisés y
vivent (T-CPU-2). Un gain, même petit, compte dès qu'il sort du bruit (DEC-130).

## Outils du contrôle

Ces outils servent `tools/check.sh` et la CI. Aucun n'entre dans le moteur ni dans un jeu.
La CI épingle leur version dans `.github/workflows/ci.yml` ; `tools/check.sh` la lit à cet endroit.

| Outil | Rôle | Version | Licence |
|-------|------|---------|---------|
| `cargo-deny` | licences, sources, interdits et avis des dépendances (étapes `deny` et `advisories`) | `CARGO_DENY_VERSION` ; installation : `tools/check.sh --cargo-deny-install` | MIT OR Apache-2.0 |
| `cargo-nextest` | lance les essais des étapes `test`, `test-all-features` et `settings-no-default`, chaque essai dans son processus ; signale les essais lents (mainteneur, 2026-12-21). Les essais de la documentation restent à `cargo test --doc` | `CARGO_NEXTEST_VERSION` (0.9.154 le 2026-12-21) ; installation : `tools/check.sh --cargo-nextest-install` | Apache-2.0 OR MIT |
| `sccache` | cache facultatif des objets compilés, éteint par défaut (`T3DD_CHECK_SCCACHE=1` l'allume). Essai du 2026-12-21 : aucun objet partagé entre deux arbres de travail, car leurs chemins diffèrent ; il faut lancer son serveur avec chaque arbre dans `SCCACHE_BASEDIRS` | non épinglée | Apache-2.0 |

## Licences admises (DEC-061)

Seules les licences permissives de la liste blanche de `deny.toml` sont admises. GPL et
LGPL étaient interdites par le brief ; le mainteneur refuse aussi **MPL-2.0** et
**CDLA-Permissive-2.0**. La liste blanche ne s'allonge que par décision du mainteneur : OFL-1.1 y est entrée le 2026-12-28, pour les polices livrées (demande 148). Deux exceptions accordées : la licence TOSL 1.0 d'OpenUSD (DEC-183) et les deux fichiers GameInput de Microsoft (DEC-273).

La stack entière a été résolue une fois, le 2026-11-16, hors du workspace : 820 paquets,
aucune licence GPL ou LGPL imposée. Trois dépendances tirent une licence refusée :

| Dépendance | Ce qui tire la licence refusée | Traitement |
|------------|--------------------------------|------------|
| `rs-utcp` | un interpréteur de script, obligatoire, et l'une de ses dépendances (MPL-2.0) | écartée ; le manuel UTCP est généré directement |
| `kira` | `triple_buffer`, obligatoire (MPL-2.0) ; ses décodeurs et l'option temps réel de sa couche de sortie, facultatifs (MPL-2.0) | écartée : le mélangeur est écrit par nous sur `cpal`, sans son option `realtime` ; on reprend les idées, pas le code (DEC-185) |
| `quinn` | son option `platform-verifier`, active par défaut (CDLA-Permissive-2.0) | gardée, option coupée |

Chaque design refait ce contrôle pour ses dépendances, sur les versions du moment : une
résolution change avec le temps.

## Contraintes sur l'éditeur

- 100 % Rust, bâti sur le système d'interface du moteur, `t3dd_ui` (DEC-040) : un seul
  système d'interface pour l'éditeur et pour les jeux.
- Le style est celui de l'éditeur de Trillion3D.
- Chaque valeur d'aspect est un réglage ; les formulaires viennent du schéma des réglages.
- La vue 3D est rendue par le moteur et affichée sans copie, sur le même device GPU.
  L'éditeur ne lui coûte rien de mesurable (DEC-039).
- L'interface est une couche gardée en mémoire : tant qu'elle ne change pas, elle n'est
  ni recalculée ni redessinée.
- Plusieurs vues possibles, résolution de la vue indépendante de l'interface.
- Barre de menus via muda ; dialogues natifs du système via `t3dd_system_ui`.
- Redessin à la demande : rien n'est rendu si rien ne change.
- Le mode Play tourne dans un process enfant, connecté à l'éditeur par protocole.
- Toute action de l'éditeur est une commande (règle n°3).

## Interdits

| Interdit | Vérification |
|----------|--------------|
| Toute dépendance GPL, LGPL, MPL ou CDLA, directe ou transitive : toute licence absente de la liste blanche (DEC-061) | `cargo deny check bans licenses sources` (étape `deny` de `tools/check.sh`), configuration `deny.toml`, avant chaque fusion de lot et en CI |
| Tout code repris d'un autre moteur | règle n°1, relecture de conformité, contrôle de conformité (`tools/check.sh conformity`) |
| C++ ou script visuel dans les projets | le contrôle de conformité (`tools/check.sh conformity`) refuse les fichiers C et C++ dans le dépôt ; le C et le C++ admis par exception vivent hors du dépôt, dans une source épinglée à un commit (mainteneur, 2026-12-21) |
| Tout nom venu d'un autre moteur | contrôle de conformité (`tools/check.sh conformity`), section du vocabulaire |

## Ajouter ou changer une dépendance

1. Le besoin et la crate sont décrits dans le design du chantier, section « Stack et
   dépendances » : version, licence, poids à la compilation, alternatives.
2. La licence figure dans la liste blanche de `deny.toml`, y compris pour les dépendances
   transitives : ni GPL, ni LGPL, ni MPL, ni CDLA (DEC-061).
3. La version est ajoutée dans `[workspace.dependencies]` du `Cargo.toml` racine ; les
   crates l'héritent avec `workspace = true`. Aucune version n'est écrite dans une crate.
4. Un écart à la stack imposée (remplacer une crate imposée, s'en passer) exige des
   chiffres : mesure comparée, sur la machine de mesure, dans le design.
5. Un choix entre plusieurs candidates se fait sur trois critères, pas sur la vitesse
   seule (DEC-102) :
   - **capable** : le design dresse la liste de ce dont le moteur aura besoin, chantiers à
     venir compris, et dit pour chaque candidate ce qu'elle offre, ce qui lui manque et ce
     que coûterait de le compléter. Une candidate qui ne couvre pas un besoin ne gagne pas
     sur sa seule vitesse ;
   - **rapide** : la mesure comparée, sur la machine de mesure ;
   - **réversible** : le reste du moteur ne dépend que de notre interface. Le design dit ce
     que changer de bibliothèque toucherait, et comment cela se contrôle.
   Quand aucune candidate ne gagne partout, on ne tranche pas par un compromis : chacune
   sert là où elle est la meilleure, derrière la même interface, et ce qui manque s'écrit
   chez nous.

## SDK propriétaires

DLSS, XeSS, Reflex, Anti-Lag 2, DirectStorage et Aftermath ont leurs propres
licences. Aucune n'est GPL, mais chacune pose des conditions de redistribution : le design
qui en intègre une cite sa licence et isole le SDK par un `cfg` de plateforme, pas par
une feature Cargo : toute feature compile sur les trois systèmes, sauf celle marquée
explicitement « propre à une plateforme » (DEC-099, DEC-117). Il dit aussi
comment le code compile sur une machine qui n'a pas le SDK. FMOD et Wwise : aucun pont (T-NON-22).
Aucun de ces SDK n'est utilisable sur la machine de mesure, à l'exception des
frameworks Apple (MetalFX, Metal IO), fournis par le système.
