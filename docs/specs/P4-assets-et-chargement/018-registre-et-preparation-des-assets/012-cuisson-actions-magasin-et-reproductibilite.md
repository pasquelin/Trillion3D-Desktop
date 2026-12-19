# registre et cuisson — 3.18 à 3.28 : actions, traces, magasin, cache d'équipe, reproductibilité, rechargement
Index : [registre et cuisson](008-registre-et-cuisson-sommaire-et-validation.md)

### 3.18 L'action et sa clé (EX-8, EX-9, EX-15, AST-F2, CL-8, CL-9)

**Une action** est un pas pur de la cuisson : des entrées connues par leur empreinte → des sorties
connues par leur empreinte. Elle est décrite par `ActionDesc` :

| Champ | Exemple | Rôle |
|-------|---------|------|
| `kind` | `texture` | la sorte (entrée de la `KindTable`) |
| `step` | `encode`, `translate`, `extract_payload`, `assemble_package`, `compile_shaders`, `thumbnail` | le pas, déclaré par la sorte |
| `subject` | `AssetId` (ou `AssetPackageId` d'un paquet généré) | l'asset que le pas traite |
| `platform` | `macos-metal`, `windows-d3d12`, `linux-vulkan`, `android-vulkan`, `ios-metal` ; les profils des consoles vivent dans leurs dépôts | le **profil de plateforme** : formats de texture, codecs, domaines présents (`render`, `audio`, `animation`) |
| `level` | `preview` (N0), `fast` (N1), `final` (N2) ; `final` pour les sortes sans niveaux | niveau de qualité |

**La clé statique** (`ActionKey`, 32 octets) :

```text
ActionKey = ContentHash(
    "t3dd.action.v1",                       // version du format de la clé
    kind, step, platform-profile-hash, level,
    cooker-fingerprint(kind, step),         // empreinte calculée du code du cuiseur (§3.19)
    recipe-bytes,                           // réglages canoniques de la recette de l'asset pour ce pas
    primary-input-hash)                     // empreinte de l'entrée principale (source, ou sortie amont)
```

Chaque champ s'écrit avec sa longueur devant (`ContentHasher` : « un appelant qui chaîne des valeurs
dont les bornes comptent écrit leurs longueurs »). **Ce qui n'y entre jamais** : un chemin absolu, une
date, un nom de personne ou de machine, le nombre de fils, l'ordre d'un parcours de dossier.
L'essai `same_project_two_folders_same_keys` cuit le même projet dans deux dossiers et compare.

**La plateforme est une entrée** : ajouter une plateforme n'invalide aucune action d'une autre (EX-15) ;
aucune action d'une plateforme ne lit une sortie d'une autre, sauf déclaration (`shared_across_platforms`,
pour une sortie neutre comme le graphe d'import).

### 3.19 L'empreinte du code d'un cuiseur (EX-9, CL-9)

**Aucune version n'est écrite à la main.** Le script de build de `t3dd_cook` (Rust, sans C) calcule,
pour chaque sorte, `cooker-fingerprint` = `ContentHash` de :

1. les fichiers sources du dossier de la sorte (`src/kinds/<sorte>/**`), triés par chemin relatif ;
2. les fichiers sources des crates de l'espace de travail que la sorte déclare dans sa liste
   (`src/kinds/<sorte>/fingerprint.toml`, clé `workspace = ["t3dd_geometry", "t3dd_asset"]`) ;
3. pour chaque crate tierce déclarée (`third_party = ["…"]`), sa ligne de `Cargo.lock` (nom, version,
   somme de contrôle) ;
4. pour les sortes qui passent par `t3dd_texture_encode_bridge`, l'empreinte des sources C et C++
   épinglées de la crate-frontière ;
5. le fichier `rust-toolchain.toml` de l'espace de travail.

L'empreinte est écrite dans un fichier généré, lu par les travailleurs (`CookKind::fingerprint`).
**Conséquences** : changer une ligne d'un cuiseur recuit sa sorte ; changer un commentaire aussi, mais
la coupure précoce (§3.20) arrête la propagation dès que la sortie est la même. Une liste de
`fingerprint.toml` qui oublie une crate lue est vue par l'essai `fingerprint_covers_dependencies` (il
compare la liste aux dépendances déclarées dans `Cargo.toml` du module de la sorte).

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Essai ou banc |
|--------------------------------|--------------|--------------|---------------|
| identifiants de version écrits à la main dans les clés de textures et de maillages ; une variable de console lue dans une clé sans que la version bouge (`CL-8`, `CL-9`) | empreinte calculée du code ; tout réglage lu passe par la trace | aucun contenu périmé servi ; aucune invalidation massive « par précaution » | `cook_fingerprint_follows_source` ; `setting_read_is_traced` |

### 3.20 La trace, les dépendances découvertes et la coupure précoce (EX-11, EX-12, Q-4, DEC-328)

**La trace** (`ActionTrace`) est la liste ordonnée de **tout ce que l'action a lu**, avec l'empreinte
lue :

| Entrée tracée | Empreinte |
|---------------|-----------|
| `Source(AssetId)` | empreinte du contenu de la source |
| `SourceFile(chemin relatif)` | empreinte d'un fichier lié qui n'a pas d'identité (le `.bin` d'un glTF) |
| `Output(step, subject, platform, level, name)` | empreinte de la sortie amont |
| `Setting(NameKey)` | empreinte de la valeur canonique du réglage |
| `Kind(KindId)` | empreinte de la table des sortes gelée |
| `AssetRegistry(query)` | empreinte du résultat d'une requête de l'index (une liste d'identités triée) |

Une action **demande** ses entrées en route, par `CookInputs` (le seul accès qu'elle a) : la demande
d'une sortie amont qui n'est pas prête **suspend** l'action ; le travailleur rend « besoin de X » ; le
planificateur fait X, puis relance l'action avec X fourni (planificateur suspensif à reprise, `003-…`
§2). Une dépendance découverte en route (une texture citée par un glTF) entre donc dans la trace sans
déclaration à la main (DEC-328 : « captées automatiquement »).

**Vérifier une action** : chercher, sous sa clé statique, les résultats gardés (jusqu'à
`cook.store.traces_per_key`, défaut 4) ; pour chacun, recalculer l'empreinte **actuelle** de chaque
entrée de sa trace (une entrée `Output` se vérifie d'abord elle-même, récursivement, mémorisé par
révision) ; le premier dont toutes les empreintes concordent est servi. Aucun ne concorde : l'action
s'exécute.

**La coupure précoce** suit de cette règle : une action en aval cite l'empreinte de la **sortie** amont,
pas la clé amont. Une source changée qui rend la même sortie (un commentaire dans un glTF, un réglage
sans effet) arrête la propagation au premier pas (`003-…` §2, §7 ; Unity l'annonce pour 6.4, Godot ne
l'a pas, `004-…`).

**La règle de la sorte inconnue** (DEC-328 : « une classe inconnue est recuite ») : une sorte dont le
cuiseur n'a pas d'empreinte calculée ne peut pas s'enregistrer (`cook.kind_without_fingerprint`) ; une
sortie dont la sorte a disparu de la table n'est jamais servie.

### 3.21 Révisions, marques et durabilité : « rien n'a changé » en temps constant

- **Révision** : un compteur `u64` du service, augmenté à chaque entrée changée (source, réglage,
  table des sortes, empreinte d'un cuiseur au démarrage d'une version neuve du programme).
- **Marque descendante** : à chaque changement, `cook-plan` suit l'**index inverse des traces**
  (entrée → actions qui l'ont lue) et marque « à vérifier » ces actions et, de proche en proche, celles
  qui lisent leurs sorties. Coût : O(actions touchées), jamais O(projet).
- **Vérification montante** : une demande (éditeur, `cook.run`, livraison) ne vérifie que les actions
  marquées ; les autres sont à jour par construction.
- **Durabilité** (modèle de Salsa, `003-…` §7) : chaque entrée porte un niveau : `volatile` (sources),
  `settings` (réglages, recettes), `stable` (empreintes des cuiseurs, table des sortes). Le service
  retient, par niveau, la révision du dernier changement. Une action dont **toutes** les entrées sont
  `stable` ou `settings` n'est pas revisitée après un changement `volatile` : un projet où l'on édite une
  texture ne repasse jamais sur les milliers d'actions qui ne lisent que des réglages.
- **« Rien n'a changé »** : aucune marque en attente et révision égale à la dernière vérification
  complète → **réponse immédiate**, sans parcours (`cook.status` rend `up_to_date` en O(1)).

**Au démarrage à froid du programme** : lecture de l'instantané de l'index et de la carte d'actions,
balayage des dates (§3.13 de la partie 011) ; seuls les changements trouvés marquent des actions. Le
coût est celui du balayage (dates seulement), pas celui des actions.

| L'app de référence fait | Nous faisons | Gain attendu | Banc |
|-------------------------|--------------|--------------|------|
| cuisson à vide : 22 s de corps de commande sur Lyra, dont 2,7 s d'évaluation des dépendances en série (`004-…` §1.2) | test de révision ; marques descendantes ; aucun paquet de démarrage à recharger | programme chaud : ≤ 50 ms à 4 000, 32 000 et 10⁶ assets ; programme froid : ≤ 1 s à 4 000 assets, ≤ 3 s à 32 000 (cibles, à mesurer) | `bench/cuisson-vide` (assets synthétiques ; pente publiée) |
| 2 500 paquets de classes non sautables recuits à chaque fois sur Fortnite | aucune sorte non sautable : toutes sont hermétiques | zéro recuisson à vide | `bench/cuisson-vide` (actions lancées = 0) |
| un changement typique touche un tiers des paquets de Fortnite | coupure précoce | le nombre d'actions rejouées suit le nombre de sorties qui changent | `bench/cuisson-coupure-precoce` |

### 3.22 Les travailleurs hermétiques (T-IO-4, EX-12, EX-13)

Un cuiseur est **hermétique** s'il ne lit que ce qu'on lui donne. Trois gardes, aucune ne dépend de la
plateforme :

1. **Par construction** : le travailleur ne reçoit que des chemins de fichiers du magasin (ses
   entrées), en lecture, et un dossier de dépôt ; le code des sortes ne voit que `CookInputs` et
   `CookOutputs` (aucun chemin, aucun dossier ouvert).
2. **Par contrôle du code** : dans `crates/t3dd_cook/src/kinds/**` et
   `crates/t3dd_import/src/translators/**`, aucun appel à `std::fs`, `std::env`, `std::time`,
   `std::process`, `std::net`, ni aux fonctions transcendantes des flottants ; `libm` à leur place
   (`007-…` §3.1). Demande de règle au contrôle de conformité (partie 009, §2.8) ; l'essai
   `kinds_name_no_ambient_call` le tient d'ici là.
3. **Par preuve** : le mode vérifié (§3.26).

**Règles de calcul déterministe** dans un cuiseur : aucune table de hachage parcourue pour écrire une
sortie (ordre trié) ; aucun hasard sauf graine dérivée de la clé ; aucune fusion en FMA écrite (`mul_add`
interdit hors d'une fonction de la sorte déclarée comme telle) ; un parallélisme interne seulement par
morceaux indépendants réunis dans l'ordre (déclaré par la sorte : `parallel_ordered`) ; zstd avec
`nbWorkers = 1` et version épinglée (`007-…` §3.2).

### 3.23 Le magasin local (Q-5, Q-12, EX-10, DEC-328)

Intégré au programme de cuisson, derrière le trait objet `ContentStore` (DEC-328 : « intégré au départ,
derrière une interface qui permet de le séparer »).

**Où** : `cook.store.dir` (défaut `<cache de la personne>/t3dd/cook/<empreinte du projet>/store`) ; le
magasin doit être sur le même volume que le dossier de dépôt des travailleurs (renommage atomique) ;
s'il est sur le volume du projet, le clonage sert l'export (`cook.store.clone`, défaut `auto`).

**Disposition** :

| Chemin | Contenu |
|--------|---------|
| `objects/<2 chiffres>/<62 chiffres>` | une sortie par fichier, nommée par son empreinte BLAKE3 ; écrite une fois, jamais modifiée ; un paquet cuit est un fichier dont les étendues sont alignées sur `F_ALIGN` à partir du début du fichier |
| `actions/snapshot.t3am`, `actions/journal.t3aj` | la carte d'actions : clé statique → jusqu'à `cook.store.traces_per_key` résultats (trace, sorties, classe de déterminisme, durée, rang d'usage) ; même forme d'instantané et de journal que l'index |
| `dev/<plateforme>.t3dt` | la table de développement de chaque plateforme (partie 013, §3.35), réécrite d'un bloc à chaque lot |
| `thumbs/<2>/<62>` | vignettes (partie 014, §3.49) |
| `scratch/<action>/` | dossiers de dépôt des travailleurs, vidés à la fin de chaque action |
| `pins.toml` | ensembles épinglés : la table de développement courante, les manifestes des `cook.release.keep` dernières livraisons |

**Éviction** (`AST`, §6 de la spec : « âge seul, sans plafond ») : par **taille et ancienneté
d'usage** (bazel-remote, `003-…` §4). Quand le magasin dépasse `cook.store.max_bytes`, une tâche de
fond retire les sorties les moins récemment servies qui ne sont pas épinglées, jusqu'à
`cook.store.low_water` (défaut 90 %), par lots de `cook.store.evict_batch`. **Complétude** : une
entrée de la carte d'actions qui cite une sortie retirée est retirée avec elle (aucun faux « déjà
cuit »). Le rang d'usage est écrit par le service (jamais la date d'accès du système de fichiers).

**Vider sans perte** (EX-10, INV-8) : `cook.store.clear {keep_pins?}` (classe `destroy`, retour :
`no_way_back` avec raison « recalculable ») ; tout se recuit depuis les sources.

#### 3.23.1 Le cache des travaux des shaders vit dans le magasin

Le design des shaders garde ses travaux compilés dans un dossier adressé par contenu
(`shader_build.job_cache.dir`, `013-…/004-…` §3.11). Pour qu'il n'existe qu'un magasin, une éviction et
un cache d'équipe :

- la **clé d'un travail** de shader (déjà un `ContentHash` sans date ni chemin, §3.11 de `013-…`) devient
  une clé statique d'action de sorte `shader`, pas `compile` ; elle entre dans la carte d'actions comme
  toute autre, avec la classe `identical` si le compilateur l'est (sinon `tolerant`, publiée) ;
- le service des shaders, processus à part, range ses sorties par trois commandes du programme de
  cuisson : `cook.store.lookup {key}` (sorties d'une clé, chemins en place), `cook.store.stage`
  (un dossier de dépôt sur le volume du magasin), `cook.store.commit {staged, key, trace}` (vérifie les
  empreintes, range, écrit la carte) ;
- `shader_build.job_cache.dir` devient le magasin ; **son dossier partagé en lecture en option est
  gardé** sous le nom `cook.store.shared_read_dir` (même promesse que 013 validé, DEC-264) : un dossier à
  la disposition du magasin, en lecture seule, consulté après le magasin local et avant le cache
  d'équipe, pour les travaux de shaders comme pour toute action `identical` ;
- la compilation d'une recette appelée par la cuisson (`compile_shaders`, §3.27) et celle que fait le
  service du rechargement trouvent donc le même résultat.

Précision écrite au texte de `013-shaders-et-pipelines/004-…`, §3.11 et §3.12, par le lot
`registre-cuisson-raccord-shaders` ; les fichiers de `t3dd_shader_build` qu'il touche sont nommés au
§14 de la partie 016.

### 3.24 Le cache d'équipe (T-IO-5, DEC-167, EX-10)

**Un petit protocole HTTP à nous**, de la forme de REAPI (carte d'actions plus stockage par contenu,
empreintes BLAKE3, vérification de complétude), pour qu'un serveur ouvert puisse le remplacer plus tard
par un adaptateur (`003-…` §4).

| Requête | Corps | Réponse |
|---------|-------|---------|
| `GET /v1/ac/<clé statique>` | — | liste des résultats (trace, sorties, signature) ; seuls ceux dont toutes les sorties sont présentes |
| `PUT /v1/ac/<clé statique>` | un résultat signé | refusé (409) si une sortie citée manque ; réservé au jeton d'écriture |
| `HEAD /v1/cas/<empreinte>` | — | 200 ou 404 |
| `GET /v1/cas/<empreinte>` | — | les octets ; le client recalcule l'empreinte et jette une sortie fausse |
| `PUT /v1/cas/<empreinte>` | les octets | le serveur recalcule l'empreinte ; réservé au jeton d'écriture |

- **Qui écrit** : la CI seule (`cook.team_cache.write_token`, lu dans l'environnement de la CI, jamais
  écrit dans le projet). Les personnes lisent.
- **Qui entre** : seulement les résultats de classe `identical` (§3.25).
- **Signature** : chaque résultat est signé par la clé de la CI (Ed25519, `ed25519-compact`) ; un client
  n'accepte que les signataires de `cook.team_cache.trusted_signers`. `[NV : aucune source lue ne décrit
  ce contrôle dans un cache de build ouvert ; c'est notre garde contre un client qui empoisonnerait le
  cache, en plus de la double cuisson de la CI]`.
- **Politique par requête** (`CachePolicy`) : `{ local: read_write | read | off, team: read | off }` ;
  la cuisson de livraison peut interdire le cache d'équipe (`cook.release.team_cache`, défaut `read`).
- **Magasin lent** : quand le 90e centile glissant du temps de réponse dépasse
  `cook.team_cache.slow_ms` (défaut `auto` : la médiane des durées des actions locales de la session,
  car prendre au cache doit coûter moins que refaire ; avant toute mesure locale, 250 ms, le délai
  médian que vise le banc du rechargement des shaders, `013-…/004-…` §3.12 ; affiné par
  `bench/cuisson-cache`), le cache d'équipe est coupé
  pour la session et c'est dit (`cook.team_cache_disabled {p90_ms}`).
- **Serveur** : `t3dd-cook-cache` (binaire de `t3dd_cook`, `hyper` en serveur) : stockage par contenu
  sur disque, éviction par taille (`cook_cache.max_bytes`) et ancienneté, vérification de complétude à
  la lecture comme à l'écriture. Tout serveur REAPI ouvert (bazel-remote, Apache-2.0) peut le remplacer
  par un adaptateur de la voie gRPC ; la voie HTTP de bazel-remote nomme le contenu en SHA-256
  (`003-…` §4) : l'adaptateur est un travail du jour où on le prend.

| L'app de référence fait | Nous faisons | Gain attendu | Banc |
|-------------------------|--------------|--------------|------|
| service externe ; partage coupé à 60 ms ; éviction par âge (§6 de la spec) | protocole ouvert, rempli par la CI, signé ; éviction par taille | serveur remplaçable ; disque borné ; cache de confiance | `bench/cuisson-cache` : taux de succès sur une branche ; temps d'une première ouverture d'un projet avec cache contre sans |

### 3.25 Les classes de déterminisme (DEC-328, Q-8)

Chaque pas déclare sa classe (`CookDeterminism`) :

| Classe | Définition | Cache d'équipe | Coupure précoce |
|--------|------------|:---:|:---:|
| `identical` | mêmes octets sur toute plateforme et tout nombre de fils (prouvé par le mode vérifié) | oui | oui |
| `tolerant` | correct, octets variables (déclaré avec sa raison) | non : local seulement | par égalité d'empreinte sur la même machine seulement |

`identical` est le but de toutes les sortes de ce design ; `tolerant` est un **état d'attente**, jamais
final (`007-…` §6), publié dans le rapport de reproductibilité. DEC-328 veut l'identité d'une machine à
l'autre : une sorte `tolerant` est un écart publié (§13 de la partie 016), avec son plan pour en
sortir.

### 3.26 Le mode vérifié et la livraison incrémentale (EX-13, DEC-328, DEC-332)

**Le mode vérifié** (`cook.verify {platform, sample?}`, travail long) :

1. pour un échantillon d'actions (`cook.verify.sample`, défaut 1,0 sous 10⁴ actions, 0,05 au-delà ;
   tirage par graine fixe, rejouable), **recuire** l'action dans un travailleur neuf, dossier de dépôt
   de nom différent, fil unique contre plusieurs fils si la sorte est `parallel_ordered` ;
2. comparer octet pour octet les sorties à celles du magasin ;
3. une différence est une **erreur nommée** `cook.nondeterministic {kind, step, subject, output,
   first_diff_offset}` ;
4. publier le **taux d'identité par sorte** (`cook.verify.report`).

**ARM contre x86-64** : la CI cuit le même commit sur une machine ARM (macOS) et une x86-64 (Linux ou
Windows) et compare les manifestes (`cook.compare {a, b}` : liste des paquets dont l'empreinte diffère,
avec le premier pas qui diverge, lu dans les traces).

**La livraison incrémentale** (DEC-332 : « permise si une cuisson complète de contrôle donne les mêmes
octets ») :

| Pas | Commande | Règle |
|-----|----------|-------|
| 1 | `cook.release {platform, profile}` | assemble les conteneurs depuis le magasin incrémental ; écrit le **manifeste de livraison** et son empreinte racine (arbre des empreintes de tous les conteneurs) ; ne signe pas encore |
| 2 | `cook.release.control {platform, profile}` | cuisson **complète** dans un magasin vide, sans cache d'équipe (`CachePolicy { local: off, team: off }`), sur cette machine ou en CI ; écrit son manifeste |
| 3 | `cook.release.seal {manifest, control}` | compare les deux empreintes racines ; **égales** → signe les tables (graine de `cook.release.key_seed`) et marque la livraison prête ; **différentes** → refus `cook.release_control_differs` avec la liste des paquets et le pas qui diverge |

`cook.release.require_control` (défaut vrai, portée projet) : faux, la livraison n'est permise que
depuis une cuisson complète (le contrôle est alors la livraison elle-même). Un contrôle n'est valable
que pour **la même empreinte d'entrée** (sources, réglages, empreintes des cuiseurs, profil) : la
commande le vérifie.

| L'app de référence fait (`004-…` §1.2, §1.3) | Nous faisons | Gain attendu | Banc |
|----------------------------------------------|--------------|--------------|------|
| « ne livrez pas en incrémental : même 0,1 % de risque est trop » ; `-IncrementalValidate` en option | livraison incrémentale scellée par un contrôle complet égal ; mode vérifié en CI chaque nuit | le gain de l'incrémental jusqu'à la livraison, sans risque non mesuré | `bench/cuisson-reproductibilite` |
| diagnostic « pourquoi recuit » par option de ligne de commande | `cook.why` toujours disponible | parité, par commande | essai `why_names_the_changed_input` |

### 3.27 « Pourquoi recuit ? », cuisson à la volée, rapport (EX-18, EX-22, EX-23)

- **`cook.why {asset, platform, step?}`** : compare la trace gardée à la précédente et rend la première
  entrée dont l'empreinte a changé (nom, ancienne, nouvelle), ou « jamais cuit », ou « cuiseur changé »
  (empreinte de code), ou « recette changée ». Essai à blanc de `cook.run` : `cook.plan {targets}` rend la
  liste des actions qui partiraient, chacune avec sa raison.
- **Cuisson à la volée** : `cook.request {asset | package, platform, priority}` met l'action en tête ;
  `cook_link` d'un hôte de développement l'appelle quand 017 rend `stream.dependency_missing` (§3.28) ;
  les shaders d'un paquet partent par l'action `compile_shaders` (`t3dd_shader_build::run`, dans le
  processus du service des shaders, `013-…/004-…` §3.11).
- **Rapport** (`cook.report {asset, platform}`, EX-23) : pour chaque asset, les étendues en ligne,
  diffusées et optionnelles, leurs tailles avant et après compression, leur codec et leur préparation,
  les pipelines listés, les dépendances dures et douces, le niveau de qualité, la classe de
  déterminisme.
- **Session rejouable** (`cook.session.export {path}`, EX-22) : écrit les commandes d'une session de
  cuisson (cibles, profils, réglages surchargés) ; rejouées sur le même commit, elles donnent les mêmes
  empreintes.

### 3.28 Le rechargement à chaud : l'orchestration (EX-19, Q-11, T-IO-11)

**Qui possède quoi** : la primitive `AssetLoader::replace` / `stream.replace` est à 017 (partie 011,
§3.23 de 017) ; l'orchestration est ici, dans le module `cook_link` : `tools/crates.tsv` donne le rechargement à chaud à `t3dd_cook` (ligne de
cette crate : « Incremental content-addressed cook and hot asset reload »), et 017 garde ce partage.

1. **Événement** : le service émet `cook.package_written {asset, package, platform, level, output,
   dev_table_generation}` **seulement si l'empreinte de sortie du paquet a changé** (coupure précoce) :
   une sortie identique ne recharge rien (`006-…` §9 : « ne jamais montrer deux fois un résultat
   identique »).
2. **Fusion** : `cook_link` garde, par asset, le dernier événement reçu depuis le dernier point de
   service (une texture qui passe N0 → N1 en moins d'une image ne recharge qu'une fois).
3. **Table de développement** : avant la permutation, `cook_link` demande le **remontage** de la table de
   développement (`io.mount` sur le même chemin : 017 compte le remontage d'une table changée parmi ses
   déclencheurs) si sa génération a changé.
4. **Permutation** : `stream.replace(handle, requester = cook_link)` pour chaque asset résident ; un asset
   non résident n'a rien à permuter.
5. **Référence manquante** (cuisson à la volée) : sur `stream.load_failed {code: stream.dependency_missing,
   asset}`, `cook_link` appelle `cook.request` (si `cook_link.on_the_fly`) puis relance la demande de
   chargement au `cook.package_written` qui suit.
6. **Vers l'éditeur** : la même chose ; la vue de l'index reçoit `asset.changed` pour l'état affiché.

| L'app de référence fait (spec) | Nous faisons | Gain attendu | Banc |
|--------------------------------|--------------|--------------|------|
| rechargement par parcours du tas et deux collectes, lots de taille un (`AST-F7`) | permutation par poignées (017), événements fusionnés, sortie identique jamais rechargée | aucune image au-delà de sa cible ; zéro rechargement inutile | `bench/rechargement` (017) : délai « fichier enregistré → écran » ; compte des `stream.reloaded` à sortie inchangée = 0 |
| réimport des dépendances inchangées (Godot, `004-…` §3) | coupure précoce | rien en aval | `bench/cuisson-coupure-precoce` |

### 3.28.1 Les règles de validation écrites par le projet

**Le besoin.** Un projet veut refuser ses propres erreurs avant qu'elles ne partent : une texture
d'interface trop grande, une matière sans parent du bon dossier, un son sans sous-titre, un nom hors de
sa convention. L'app de référence le fait par des classes de validation de l'éditeur, lancées à
l'enregistrement, à la demande ou par un programme en ligne de commande (« Data Validation »,
<https://dev.epicgames.com/documentation/unreal-engine/data-validation-in-unreal-engine>, lu le
2026-12-19). Chaque passage recharge et revalide chaque asset demandé, dans le processus de l'éditeur.

**Le contrat : une règle en Rust par sorte d'asset** (`AssetRule`, partie 015, §4.2). Une règle déclare
les sortes qu'elle lit, sa gravité par défaut (`error`, `warning`, `info`) et une fonction `check`. Elle
lit l'asset **par la même porte qu'un cuiseur** (`CookInputs`) : la source, la recette, une sortie déjà
cuite, un réglage. Elle rend des messages typés (code, chemin du champ, données), jamais du texte libre.
Elle n'écrit rien. Les règles d'un projet vivent dans une crate d'outil du projet, liée au programme de
cuisson comme les cuiseurs des autres chantiers (§3.50, partie 014) `[à vérifier par le lot
registre-cuisson-validation : le chemin de liaison d'une crate d'outil du projet au programme de
cuisson, design 008-modules-et-compilation]`. Le moteur livre quelques règles de base, éteintes par
défaut sauf `cook.parent_missing`.

**Une validation est une action de la cuisson** (§3.18), comme les « validation actions » de Bazel : une
action à part, qui ne produit rien d'employé ailleurs, et qui ne retarde pas les autres sorties
(<https://bazel.build/extending/rules>, section « Validation Actions », lue le 2026-12-19). Sa clé contient l'empreinte du code de la règle
(§3.19) et la trace de ce qu'elle a lu (§3.20). Conséquences :

- **Incrémental vrai.** Un asset inchangé n'est jamais revalidé ; une règle changée revalide seulement
  les assets des sortes qu'elle lit ; une sortie cuite inchangée coupe la chaîne (coupure précoce).
- **Hors de l'éditeur.** Les validations tournent dans les travailleurs du programme de cuisson, à la
  classe `Economy` (`cook.thread_class`). L'éditeur ne voit que des événements.
- **Partagée.** Un résultat de validation est une sortie `identical` : le cache d'équipe la sert (§3.24) ;
  une machine neuve ne revalide pas ce que la CI a déjà validé.

**Quatre moments, un seul chemin.**

| Moment | Ce qui se passe | Réglage | Défaut |
|---|---|---|---|
| à l'enregistrement d'un asset (fichier changé, `asset.changed`) | la validation part avec la cuisson de l'asset ; le résultat arrive en événement `asset.validated` ; **l'enregistrement n'attend jamais** | `asset.validate.on_save` | `report` : le panneau montre le problème ; `block_release` : l'asset est marqué « refusé à la livraison » tant qu'une erreur reste ; `off` |
| à la cuisson d'une livraison (`cook.release`) | toutes les règles actives, sur la clôture livrée ; une erreur arrête la livraison avec la liste (`cook.release_validation_failed`) | `asset.validate.on_release` | `errors_fail` ; `warnings_fail` ; `off` (refusé si `cook.release.require_control` est vrai) |
| en intégration continue | `asset.validate {scope: project, fail_on: error}` rend un code de sortie et un rapport lisible par machine ; étape `asset-validate` de la CI | `asset.validate.ci_fail_on` | `error` |
| à la demande | `asset.validate {assets ou folder ou query}` | — | — |

**Les gravités se règlent par le projet** : `asset.validate.severity` (table code → gravité) relève ou
baisse une règle, ou l'éteint. Une exception se pose **sur l'asset**, avec sa raison écrite
(`asset.validate.waive {asset, code, reason}`), gardée dans le fichier d'identité ; une exception sans
raison est refusée (`asset.waiver_without_reason`).

| L'app de référence fait | Nous faisons | Gain attendu | Banc ou essai |
|---|---|---|---|
| validation dans le processus de l'éditeur, asset rechargé et revalidé à chaque passage | action de la cuisson, adressée par contenu, dans les travailleurs | revalider un projet inchangé ne coûte rien ; l'éditeur ne saccade pas | `bench/validation-assets` ; `unchanged_asset_is_not_revalidated` |
| règle écrite en script ou en C++, au choix | règle en Rust, typée, avec empreinte calculée | une règle changée revalide ses seules sortes | `changed_rule_revalidates_its_kinds_only` |
| exclusion par dossier | exception par asset, avec raison gardée | aucune erreur masquée sans trace | `waiver_needs_a_reason` |
