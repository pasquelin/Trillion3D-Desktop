# jeu livré — 3.25 à 3.36 : signature, notarisation, droits, fiche d'identité, symboles
Index : [jeu livré](025-jeu-livre-sommaire-et-validation.md)

Règle commune : **les outils des plateformes sont enveloppés** par la commande de production (DEC-343,
Q-18). Chaque outil est un processus enfant lancé par `t3dd_process_transport` ; sa sortie est lue ligne à
ligne et rendue dans `project.bundle.progress` ; son code de sortie et ses messages entrent dans le rapport
de production. Aucun outil n'est lancé à la main (EX-8). Aucun secret n'est écrit dans le projet : les
identités et les clés sont des réglages de portée `user` (fichier de la personne, hors du dépôt), ou des
noms d'entrées du trousseau du système.

### 3.25 L'identité de l'application (toutes plateformes)

| Réglage | Type | Défaut | Rôle |
|---------|------|--------|------|
| `project.bundle.identity.name` | texte (1 à 64) | le nom du projet (`project.toml`) | nom affiché |
| `project.bundle.identity.file_name` | texte (1 à 64, lettres, chiffres, `-`) | dérivé du nom | nom des fichiers |
| `project.bundle.identity.id` | texte, domaine inversé | vide : niveaux `check` et `production` refusés sans lui (`project.bundle.identity_missing`) | `CFBundleIdentifier`, nom de paquet Android, nom de l'application Windows |
| `project.bundle.identity.publisher` | texte | vide (même refus) | éditeur affiché, ressources Windows |
| `project.bundle.identity.data_folder` | texte (1 à 64, sûr pour le système) | dérivé de `id` | dossier des données du joueur (partie 030, §3.40) |
| `project.bundle.version` | texte `MAJEUR.MINEUR.CORRECTIF` | `0.1.0` | version affichée et comparée (partie 027, §3.7) |
| `project.bundle.build_number` | entier | `auto` = compteur de `releases.json` + 1 | `CFBundleVersion`, `versionCode` Android, quatrième champ Windows |
| `project.bundle.icon` | chemin d'une image carrée PNG d'au moins 1 024 pixels | l'icône du gabarit de projet | toutes les tailles sont dérivées par l'étape `assemble` (`.icns`, `.ico`, mipmaps Android, jeu d'icônes iOS) |
| `project.bundle.copyright` | texte | vide | ressources Windows, fiche d'identité Apple |

### 3.26 macOS : signature, notarisation, agrafage, contrôle local (DEC-300 point 5, DEC-343)

**Les commandes enveloppées** (outils du système et des outils en ligne de commande d'Apple ; la présence
est vérifiée au plan par `xcrun --find <outil>`) :

| Étape | Niveau | Ligne lancée (arguments variables entre chevrons) |
|-------|--------|---------------------------------------------------|
| `assemble` | tous | `lipo -create <aarch64> <x86_64> -output <.app>/Contents/MacOS/<nom>` (si deux architectures) ; `dsymutil` à l'étape `symbols` |
| `sign` | `test` | `codesign --force --sign - --entitlements <droits> <.app>` (signature « ad hoc ») |
| `sign` | `check`, `production` | `codesign --force --options runtime --timestamp --entitlements <droits> --sign <identité> <.app>` ; chaque exécutable imbriqué est signé avant le paquet, du plus profond au plus haut (jamais `--deep` pour signer) |
| `verify` | `test` | `codesign --verify --strict <.app>` |
| `verify` | `check` | idem, puis `syspolicy_check notary-submission <.app>` (macOS 14 et plus ; sur une version plus ancienne, l'étape le dit et passe au seul `codesign --verify`) |
| `notarize` | `production` | `ditto -c -k --keepParent <.app> <.zip>` ; `xcrun notarytool submit <.zip> <identifiants> --wait --timeout <délai> --output-format json` ; `xcrun notarytool log <identifiant de l'envoi> <identifiants> <journal.json>` lu **toujours**, même en succès (Apple, 023 §2.1 [S1]) |
| `staple` | `production` | `xcrun stapler staple <.app>` |
| `archive` | `production` | `hdiutil create -volname <Nom> -srcfolder <dossier> -format <format> <.dmg>` ; `codesign --timestamp --sign <identité> <.dmg>` ; envoi de l'image (`notarize`, second envoi), `stapler staple <.dmg>`, puis `syspolicy_check distribution <.app>` sur l'application agrafée |

**Deux envois par livraison** : l'application seule, puis l'image disque. Raison : `syspolicy_check
distribution` échoue sur une application dont seul le conteneur est agrafé (023 §2.2 [S8]) ; on agrafe
l'application, puis l'image. La limite de 75 envois par jour (023 §2.1 [S1]) laisse 37 livraisons par jour.

**Identifiants de notarisation** (`project.bundle.macos.notary.credentials`, portée `user`) : soit un
profil du trousseau (`keychain_profile`, créé une fois par `xcrun notarytool store-credentials`), soit une
clé d'API d'App Store Connect (`api_key_path`, `api_key_id`, `api_issuer`). Sans identifiants, le niveau
`production` est refusé au plan (`project.bundle.notary_credentials_missing`).

**Attente** : `project.bundle.macos.notary.timeout_s` (défaut 3 600 : Apple dit 15 minutes pour 98 % des
envois, 023 §2.1) ; un refus d'Apple rend le journal du service dans le rapport, ligne par ligne, avec le
code `project.bundle.notary_rejected`.

**Format de l'image** : `project.bundle.macos.dmg_format` (défaut `ULFO`, compression lzfse ; choix `UDZO`,
`UDRO`) ; la taille et la durée par format se publient par `bench/signature-mac`.

| L'app de référence fait (spec §4.3) | Nous faisons | Gain attendu | Banc |
|-------------------------------------|--------------|--------------|------|
| identité « Apple Development », runtime durci absent, aucune notarisation (`LVR-F9`) | Developer ID, runtime durci, horodatage dès `check` ; notarisation et agrafage à `production` | application acceptée par Gatekeeper sans geste de l'auteur | essai `production_mac_passes_syspolicy_check` |
| trois `xcodebuild` et un projet régénéré (`LVR-F5`) | `.app` écrite par nous, sept outils d'Apple enveloppés | durée fixe en moins | `bench/signature-mac` |
| aucun test local d'une distribution | niveau `check` : les contrôles du service sans envoi | dizaines de secondes au lieu de 5 à 15 minutes | `bench/signature-mac` |

### 3.27 macOS : profils et droits par module (EX-13, Q-11, Q-19)

| Profil (`project.bundle.macos.profile`) | Bac à sable | Droits posés | Notarisation | Contenu |
|-----------------------------------------|-------------|--------------|--------------|---------|
| `direct` (**défaut**, DEC-343) | non | ceux des modules pris seulement | oui | hors de l'application (partie 027, §3.10) |
| `direct_steam` | non | ceux des modules, plus `com.apple.security.cs.disable-library-validation` et `com.apple.security.cs.allow-dyld-environment-variables` (la bibliothèque et l'affichage de Steam viennent d'une autre équipe, 023 §2.3 [S8]) | oui | hors de l'application |
| `store` | oui (`com.apple.security.app-sandbox`) | ceux des modules, plus les droits du bac à sable qu'ils demandent | non (le magasin) | dans l'application |

**Table des droits par module** (`t3dd_bundle::apple::rights`, une ligne par module, écrite une fois) :

| Module pris | Droit du runtime durci | Droit du bac à sable (profil `store`) |
|-------------|------------------------|----------------------------------------|
| `net` | aucun | `com.apple.security.network.client` (et `network.server` si le jeu héberge, réglage `net` du projet) |
| capture du micro (module audio, entrée) | `com.apple.security.device.audio-input` | même droit |
| caméra (module `ar`, s'il est pris) | `com.apple.security.device.camera` | même droit |
| mods en compilation native (`mods.execution = native`, D-9) | `com.apple.security.cs.allow-jit` | même droit |
| tout autre | aucun | aucun |

Le réglage `project.bundle.macos.extra_entitlements` (liste de clés booléennes) ajoute un droit à la main ;
le rapport de production le signale (« droit posé par l'auteur »). Le fichier de droits est écrit par
`t3dd_bundle::apple::entitlements` (texte de liste de propriétés, même écrivain que la fiche d'identité).
Le droit de débogage `com.apple.security.get-task-allow` n'est jamais posé aux niveaux `check` et
`production` (023 §2.1).

**Pourquoi pas de bac à sable par défaut** : il n'est exigé que par le magasin ; Steam ne lance pas une
application sous bac à sable (023 §2.3 [S5, S8]).

**Exemple : droits d'un jeu en profil `direct_steam` qui prend `net` et la capture du micro** (écrits par
`entitlements`, une clé par ligne, triées) :

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>com.apple.security.cs.allow-dyld-environment-variables</key><true/>
	<key>com.apple.security.cs.disable-library-validation</key><true/>
	<key>com.apple.security.device.audio-input</key><true/>
</dict>
</plist>
```

Le profil `direct` du même jeu ne garde que la troisième clé ; `net` n'y ajoute rien (pas de bac à sable).
Essai `rights_follow_taken_modules` : pour chaque profil et chaque ensemble de modules d'essai, le fichier
attendu octet pour octet.

### 3.28 Windows : deux voies de signature, au choix du projet (DEC-343, Q-15)

`project.bundle.windows.signing.way` : `artifact_signing`, `certificate` ou `unset`. **Aucun défaut
imposé** (DEC-343) : la valeur de départ `unset` fait refuser les niveaux `check` et `production` avec le
code `project.bundle.windows_signing_way_unset`, dont le message nomme les deux voies et leurs conditions
(023 §2.5 [S19]).

| Voie | Ligne lancée | Réglages (portée `user` sauf mention) | Condition (source) |
|------|--------------|---------------------------------------|--------------------|
| `artifact_signing` | `signtool sign /fd SHA256 /tr <horodatage> /td SHA256 /dlib <Azure.CodeSigning.Dlib.dll> /dmdf <metadata.json> <fichier>` | `project.bundle.windows.signing.dlib_path`, `.metadata_path` (le fichier JSON de l'adresse régionale, du compte et du profil de certificat) ; horodatage `project.bundle.windows.signing.timestamp_url` (défaut `http://timestamp.acs.microsoft.com`, portée projet) | `signtool` 10.0.2261.755 au moins ; certificat de trois jours, horodatage obligatoire (Microsoft Learn, 2026-05-16, lu le 2026-12-18) ; organisations des États-Unis, du Canada, de l'Union européenne, du Royaume-Uni ; particuliers des États-Unis et du Canada (023 §2.5 [S19]) |
| `certificate` | `signtool sign /fd SHA256 /tr <horodatage> /td SHA256 /sha1 <empreinte du certificat> <fichier>` (certificat dans le magasin de la machine, clé dans un module matériel) | `project.bundle.windows.signing.cert_sha1`, `.timestamp_url` (sans défaut : celui de l'autorité qui a vendu le certificat) | clé en module matériel depuis le 2023-06-01 ; 460 jours au plus depuis le 2026-03-01 (023 §2.5 [S19]) |

- **Tous les exécutables** sont signés avec la même identité (`<nom>.exe`, `<nom>-v3.exe`) ; aucun fichier
  n'est modifié après la signature (023 §2.5).
- **Contrôle** : `signtool verify /pa /v <fichier>` à l'étape `verify`.
- **SmartScreen** : aucune procédure ; la réputation suit l'identité constante (023 §2.5). Le rapport le
  rappelle à la première livraison d'une identité neuve.
- **Ressources de l'exécutable** : notre écrivain de fichier `.res` (format public des ressources de
  Windows) écrit l'icône, les informations de version (`VS_VERSIONINFO` : nom, éditeur, version, droits) et
  le manifeste de l'application (conscience de la densité par écran, chemins longs, page de code UTF-8) ;
  l'étape `compile` passe ce fichier à l'éditeur de liens par `-C link-arg=<fichier.res>` (l'éditeur de
  liens de Microsoft et `lld-link` acceptent un `.res` en entrée). Aucun compilateur de ressources externe.

| L'app de référence fait (spec §4.6) | Nous faisons | Gain attendu | Essai ou banc |
|-------------------------------------|--------------|--------------|---------------|
| signature seulement sur demande ou sur la machine de l'éditeur ; certificat cherché par nom ; serveurs d'horodatage figés dans le code | deux voies au choix du projet, refus nommé tant qu'aucune n'est choisie, horodatage en réglage | aucun jeu livré non signé par oubli aux niveaux `check` et `production` | `windows_signing_way_unset_is_refused` |
| lanceur d'amorçage à la racine, ressources réécrites | aucun lanceur ; ressources écrites dans l'exécutable à l'édition des liens | un fichier de moins à signer | `windows_manifest_declares_per_monitor_dpi` |
| installateurs de prérequis rangés en fichiers libres | aucun prérequis : exécutable lié statiquement, bibliothèque d'exécution de Rust incluse (`crt-static` sous MSVC, réglage `project.bundle.windows.static_crt`, défaut vrai) | le jeu se lance sur un système neuf | essai sur une machine Windows neuve (conçu sans être mesuré) |

### 3.29 Linux

- **Compilation** dans l'image du SDK de Steam Runtime 4 (Debian 13), l'environnement que Valve recommande
  aux jeux natifs neufs (023 §2.6 [S20]) : réglage `project.bundle.linux.sdk_image` (défaut vide : la
  compilation se fait sur la machine ; le canal `steam` refuse le vide, `project.bundle.linux_sdk_missing`).
  L'image est lancée par l'outil de conteneurs nommé `project.bundle.linux.container_tool` (`podman` ou
  `docker`, défaut `podman`), dossier du projet monté en lecture, dossier de sortie en écriture.
- **Forme** : un dossier ordinaire (Valve : ni AppImage ni autre emballage, 023 §2.6) ; un fichier
  `<nom>.desktop` (spécification de freedesktop.org : `Name`, `Exec`, `Icon`, `Categories=Game;`) ; icônes
  aux tailles du réglage `project.bundle.linux.icon_sizes` (défaut `[64, 128, 256, 512]`, pari : les tailles
  courantes des bureaux, à confirmer sur la spécification des thèmes d'icônes de freedesktop.org au lot).
- **Canal direct** : archive `<nom>-<version>-linux-<arch>.tar.zst` (tar par la crate `tar`, zstd par
  `t3dd_zstd_c_bridge` sous `encode`) et sa signature Ed25519 détachée `.sig`, faite par la graine de
  livraison de 018 (`cook.release.key_seed`) ; la clé publique est celle du projet (`io.trust.project_key`).
- **Aucune signature imposée** par le système (023 §2.6) ; Flatpak : non étudié (risque R-6, partie 031).

| L'app de référence fait (spec §4.6) | Nous faisons | Gain attendu | Essai ou banc |
|-------------------------------------|--------------|--------------|---------------|
| un script de lancement à la racine ; aucune signature ; société figée dans le chemin des données | exécutable direct, signature détachée du canal direct, données sous `data_folder` | archive vérifiable par le joueur ; aucun script | `linux_archive_signature_verifies` |
| retrait total des symboles, fichier séparé relié par un lien de débogage (ce qu'elle fait bien) | idem, plus l'identifiant de construction forcé et le format commun | lecture d'un rapport sans la machine d'origine | `crash_report_reads_with_kept_symbols` |

### 3.30 La fiche d'identité Apple et les langues (EX-10, EX-14, `presentation.md` 17.14 D4)

**Une seule écriture** : `t3dd_bundle::apple::facts(spec: &AppleFacts) -> String`, reprise telle quelle
de l'éditeur (`crates/t3dd_editor/src/bundle.rs`, fonction `facts`, et la liste de `build.rs`), qui reçoit
les identifiants et la langue de repli en arguments. L'éditeur la prend par sa dépendance à `t3dd_bundle`
et son script de construction par un `#[path]` vers le même fichier (`presentation.md` 17.14 D4), la ligne
`cargo::rerun-if-changed` suivant le fichier. Lot `jeu-livre-fiche-apple`.

| Clé | Valeur | Source |
|-----|--------|--------|
| `CFBundleName`, `CFBundleDisplayName` | `identity.name` | §3.25 |
| `CFBundleExecutable` | `identity.file_name` | §3.25 |
| `CFBundleIdentifier` | `identity.id` | §3.25 |
| `CFBundlePackageType` | `APPL` | format d'Apple |
| `CFBundleShortVersionString`, `CFBundleVersion` | `version`, `build_number` | §3.25 |
| `NSHighResolutionCapable` | vrai (EX-14, contre `LVR-F8`) | déjà dans la fiche de l'éditeur |
| `LSMinimumSystemVersion` | `project.bundle.macos.minimum_version` (défaut : le minimum de la cible de Rust la plus haute des architectures livrées) | réglage |
| `LSApplicationCategoryType` | `public.app-category.games` | réglage `project.bundle.macos.category` |
| `LSSupportsGameMode` | vrai | réglage `project.bundle.macos.game_mode` |
| `CFBundleDevelopmentRegion` | le champ de repli de la table des langues du projet | `presentation.md` 17.14 (2), (3) |
| `CFBundleLocalizations` | les identifiants Apple des langues cuites (`cook.release.cultures`, 018) | idem |
| `CFBundleIconFile` | l'icône dérivée | §3.25 |
| `NSMicrophoneUsageDescription`, `NSCameraUsageDescription` | texte de l'auteur, présent seulement si le module qui demande le droit est pris | réglages `project.bundle.macos.usage_texts.*` |
| `ITSAppUsesNonExemptEncryption` | faux (profil `store`) | réglage |

Android déclare les mêmes langues par `localeConfig` (fichier de ressources écrit par `t3dd_bundle::android`).

### 3.31 Android, iOS, consoles, web

| Plateforme | Forme | Signature | Outils enveloppés | État |
|------------|-------|-----------|-------------------|------|
| Android | APK (canal direct) ou AAB (magasin) écrit par nous (crate `zip`) ; bibliothèque du jeu `lib<nom>.so` alignée sur 16 Kio (pages de 16 Kio d'Android 15) ; conteneurs stockés sans compression, alignés sur 16 384 (§3.13 de la partie 028) | `apksigner sign --ks <magasin de clés> <apk>` (schéma v2 et plus) ; AAB : clé de téléversement de l'auteur | `apksigner`, `bundletool` (pour vérifier un AAB), `zipalign` non requis (notre écrivain aligne) | conçu sans être mesuré |
| iOS, iPadOS | IPA : `Payload/<Nom>.app` (fiche §3.30, profil d'approvisionnement `embedded.mobileprovision`) | `codesign --sign <identité Apple Distribution> --entitlements <droits tirés du profil>` | `codesign`, `security cms -D` (lire le profil) ; aucun projet d'Xcode | conçu sans être mesuré (aucun appareil) |
| consoles (PlayStation, Xbox, Switch) | trait `BundlePlatform` réalisé dans le dépôt privé de chaque console, sous l'accord du constructeur (DEC-148) | outil du kit | outils du kit | conçu dans son dépôt |
| web | la cible `web` rend le plan de l'export (P8) | aucune | — | renvoi |

### 3.32 Les symboles séparés (EX-3, Q-2, DEC-300 point 7)

| Plateforme | Informations de débogage (variables d'environnement de Cargo posées par la commande) | Ce que fait l'étape `symbols` | Ce qui reste dans l'exécutable |
|------------|------------------------------------------------------------------------------------------|-------------------------------|--------------------------------|
| macOS, iOS | `DEBUG=line-tables-only`, `SPLIT_DEBUGINFO=packed` → `.dSYM` | range le `.dSYM` ; écrit le fichier de symboles de Breakpad (`dump_syms`) | aucun symbole (`strip = "symbols"`) ; l'UUID du binaire (`LC_UUID`) |
| Windows | même `DEBUG`, `SPLIT_DEBUGINFO=packed` → `.pdb` | range le `.pdb` ; écrit le `.sym` | le nom du `.pdb` seul, jamais son chemin (option `/PDBALTPATH:%_PDB%` passée à l'éditeur de liens) ; GUID et âge |
| Linux, Android | même `DEBUG`, `SPLIT_DEBUGINFO=packed` → `.dwp` ; identifiant de construction forcé par `-C link-arg=-Wl,--build-id=sha1` | range le `.dwp` ; écrit le `.sym` | aucun symbole ; la note de l'identifiant de construction |

**Mieux que l'app de référence** : elle laisse la table des noms de fonctions dans l'exécutable Mac
(`LVR-F1`) et produit trois formats de symboles selon la plateforme ; nous ne laissons aucun nom, et nous
ajoutons un **format commun** (Breakpad) lisible sur n'importe quelle machine par `project.crash.read`.

**Les symboles selon le niveau de preuve** :

| Niveau | Symboles produits | Rangés au magasin | Contrôle des traces |
|--------|-------------------|-------------------|---------------------|
| `test` | oui (mêmes options de compilation : le binaire est le même) | oui, sous la version courante suivie de `-test` | oui |
| `check` | réemployés de `test` (même empreinte de `compile`) | déjà rangés | oui |
| `production` | réemployés | renommés sous la version publiée ; jamais effacés par défaut | oui |

Un binaire jamais compilé deux fois garantit que les symboles gardés correspondent au binaire remis.

### 3.33 Les chemins de la machine de build (DEC-067, DEC-095)

- **Décision** (DEC-350) : le premier lot qui compile un jeu livré (`jeu-livre-socle-commande`) passe la
  toolchain à 1.101 et pose `trim-paths = "object"` au profil `game-release` (Cargo Book, « Profiles », et
  CHANGELOG de Cargo 1.101, lus le 2026-12-18) : chemins du dépôt remplacés par `.`, du registre par
  `/cargo/registry/…`, du sysroot par `/rustc/<commit>`.
- **Le fichier de correspondance** `<binaire>.trim-paths.json` porte des chemins absolus : il **n'est jamais
  livré** ; l'étape `stage` le range dans le magasin de symboles.
- **Ce qui reste** : les emplacements des paniques (fichier, ligne) sous une forme **relative**
  (`./crates/…`) ; les retirer demande l'option instable `-Z location-detail` (Rust Unstable Book, lu le
  2026-12-18), refusée (toolchain stable, DEC-045). Écart déclaré, partie 031 §13 ; aucun chemin de la
  machine ni nom de compte ne reste.
- **Sous macOS**, `split-debuginfo = "packed"` garde les entrées OSO (chemins des fichiers objets) hors de
  l'exécutable (Cargo Book, « Profiles », lu le 2026-12-18).

### 3.34 Le magasin de symboles

```
<projet>/build/symbols/<version>-<build_id>/
  <nom>.<plateforme>.<arch>.<niveau cpu>.sym      fichier de Breakpad (texte), un par exécutable
  <nom>.dSYM/ | <nom>.pdb | <nom>.dwp              fichier natif
  <nom>.trim-paths.json                            correspondance des chemins (Cargo 1.101), jamais livré
  build.json                                        version, cible, sortie, marque de construction, empreintes
```

- `build_id` : l'UUID Mach-O, le GUID et l'âge du PE, ou l'identifiant de construction ELF, en hexadécimal.
- **Jamais livré** : l'étape `verify` refuse un fichier du magasin dans la liste des fichiers livrés
  (`project.bundle.symbols_in_bundle`).
- **Garde** : `project.bundle.symbols.keep_versions` (défaut 0 = toutes) ; `project.symbol.remove
  {version}` (destructrice, essai à blanc) libère la place (DEC-131).
- `project.symbol.list` rend les versions gardées, leur taille, leurs identifiants.

**Exemple de `build.json`** (format `t3dd.symbols_build.v1`) :

```json
{"version":"1.4.2","build_number":57,"target":"aarch64-apple-darwin","output":"production",
 "cpu_level":"apple-m1","build_id":"5f1c…(32 chiffres hexadécimaux)","executable_digest":"…",
 "build_mark":"t3dd.build_mark.v1;output=production;…;end;","toolchain":"1.101.0",
 "files":{"breakpad":"jeu.macos.aarch64.apple-m1.sym","native":"jeu.dSYM"}}
```

**Ce que l'auteur fait d'un rapport reçu** : il lance `project.crash.read {report}` ; la commande lit
l'identifiant de construction de chaque module dans le minidump, trouve le dossier
`symbols/<version>-<build_id>/` correspondant et rend la pile lisible. Un rapport d'une version dont les
symboles ont été effacés le dit par `project.crash.symbols_missing` et rend les trames en « module +
décalage », toujours lisibles plus tard si le dossier revient.

**Taille** : le magasin grossit d'environ la taille des informations de débogage par version et par
architecture ; `project.symbol.list` la rend ; `bench/build-application` la publie pour le jeu d'essai.

### 3.35 Le contrôle du binaire livré (EX-3)

L'étape `verify` lit chaque exécutable livré comme des octets (sans le lancer) et refuse :

| Trace | Comment elle est cherchée | Code |
|-------|---------------------------|------|
| un chemin de la machine de build | les préfixes absolus lus sur la machine (racine du dépôt, `CARGO_HOME`, sysroot, dossier personnel) cherchés par `memchr::memmem` | `project.bundle.build_path_in_binary {path, offset}` |
| un nom de fonction du moteur ou du jeu | les noms décorés (formes `_ZN` et `_R`) et non décorés des fonctions du fichier `.sym` de ce binaire, cherchés de même | `project.bundle.symbol_in_binary {name, offset}` |
| une option d'essai ou une aide d'essai | la règle de `dev.shipped_build.check` appelée sur le jeu (D-10) | codes de `dev.shipped_build.*` |
| une sortie différente de celle demandée | la marque de construction (`t3dd_project::build_mark`) | `project.bundle.output_mismatch` |
| la clé de développement de la machine | la règle de `dev.shipped_build.development_key` | code existant |
| une clé de contenu | les 32 octets de toute clé de `cook.release.key_file` cherchés dans le binaire | `project.bundle.content_key_in_binary` |

Le banc `bench/binaire-sans-trace` publie les mêmes comptes sur chaque plateforme construite ; seuil : 0.

**Contrôles propres à chaque plateforme**, en plus de la table ci-dessus :

| Plateforme | Contrôle | Niveau |
|------------|----------|--------|
| macOS | `codesign --verify --strict` ; droit `get-task-allow` absent ; runtime durci présent (`codesign --display --verbose`) ; `syspolicy_check` | `test` (le premier), `check` et `production` (tous) |
| Windows | `signtool verify /pa` ; ressources de version présentes ; aucune bibliothèque dynamique hors du système (table d'imports lue par la crate `object`, déjà dans la chaîne de `dump_syms`) | `check`, `production` |
| Linux | aucune bibliothèque hors de celles du conteneur de Steam Runtime (table des dépendances dynamiques lue par `object`) ; signature détachée vérifiée | tous |
| Android | `apksigner verify` ; conteneurs stockés et alignés | tous |
| iOS | `codesign --verify` ; profil d'approvisionnement valable et non expiré | `check`, `production` |

### 3.36 La protection du contenu (EX-4, DEC-300 point 2)

- **Par défaut** : les tables des conteneurs sont **signées** par la graine de livraison (018 §3.36) ; le
  jeu ne porte que la clé publique ; un conteneur modifié est refusé au montage (017 §3.14). Aucune clé
  secrète n'est dans le jeu.
- **Au choix de l'auteur** : le chiffrement par étendue de 018 (`cook.release.encrypt`) ; la clé **n'est
  jamais compilée** : le jeu la reçoit à l'activation (service de la boutique ou du serveur de l'auteur) et la
  donne au moteur par `io.key.add` (demande D-4) ; un conteneur dont la clé manque attend, nommé.
- **Contrôle** : la ligne « clé de contenu » du §3.35.
