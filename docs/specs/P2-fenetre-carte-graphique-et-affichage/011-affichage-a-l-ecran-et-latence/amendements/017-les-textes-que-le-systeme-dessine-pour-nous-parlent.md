# Les textes que le système dessine pour nous parlent la langue de l'éditeur

Spec : [`001-mires-sommaire-et-validation.md`](../001-mires-sommaire-et-validation.md) · amendement 17 de cette spec.

**Précision, « Les textes que le système dessine pour nous parlent la langue de l'éditeur » (2026-12-03 ; validé par DEC-233 après neuf lectures de sa conformité, ses écarts versés ; question 20 répondue le 2026-12-03, « Laisser le Mac décider » (option 3),
l'amendement accordé en place le même jour ; repris le même jour après sa conformité
(`.claude/worktrees/comptes-rendus/conformite/presentation-amendement-17-langue-conformite-2026-12-03.md` : 1 grave,
9 moyens, 12 mineurs), puis après sa seconde conformité
(`…/presentation-amendement-17-langue-conformite-2-2026-12-03.md` : 1 grave, 6 moyens, 8 mineurs), puis après sa
troisième (`…-3-2026-12-03.md` : 5 moyens, 9 mineurs) sa quatrième (`…-4-2026-12-03.md` : 3 moyens, 1 mineur) et sa
cinquième (`…-5-2026-12-03.md` : 4 moyens, 2 mineurs), puis après sa sixième (`…-6-2026-12-03.md` : 3 moyens,
7 mineurs), sa septième (`…-7-2026-12-03.md` : 1 moyen, 8 mineurs) et sa huitième (`…-8-2026-12-03.md` : 1 moyen,
5 mineurs), puis après sa neuvième (`…-9-2026-12-03.md` : 2 mineurs), chacun repris écart par écart en 17.17 ; question 21
répondue le 2026-12-03, « La variante proche » (option 1), le téléchargement de `sys-locale` autorisé, et la
question 23 répondue, « Une phrase, sans bouton » (option 1), le même jour))** : le constat du
mainteneur du 2026-12-03, ses mots : « attention au multi langue ». Sur la même machine, réglée en français,
l'éditeur lancé comme programme nu (`target/release/p2-apercu`) montre en anglais le menu que le système ouvre au
survol du bouton vert (« Move & Resize », « Fill & Arrange », « Full Screen »), alors que ses propres menus
(Fichier, Édition…) sont en français ; le Finder montre le même menu en français (« Déplacer et redimensionner »,
« Remplir et organiser », « Plein écran ») et, en plein écran, « Quitter le mode plein écran », « Placer la
fenêtre à gauche de l'écran », « Placer la fenêtre à droite de l'écran » (trois captures regardées par l'agent qui
conduit et par l'architecte). Aucune spec n'en fait une exigence écrite : la règle vient du constat, de DEC-275
(une application de bureau emploie le système) et de DEC-277 (ce que voit la personne, au moins aussi bien que
l'éditeur étudié). **Aucune promesse n'est retirée** (DEC-264) : `editor.language` garde « immédiat » pour nos
mots (`editeur.md` §9) ; ce qui s'ajoute dit quand les textes du système les rejoignent. Le statut et le bloc
« Validation » ne changent pas. **Qui valide quoi** (mineur 10) : **ce que voit la personne est au mainteneur** :
les questions 20, 21 et 23 (répondues le 2026-12-03) ; **le reste est validable par l'agent qui conduit (DEC-233)** : c'est la correction d'un défaut que le
mainteneur a relevé, sans capacité que la personne n'ait déjà (les amendement [`015-les-boutons-du-systeme-a-gauche-de-notre-en-tete`](015-les-boutons-du-systeme-a-gauche-de-notre-en-tete.md) et amendement [`016-le-plein-ecran-du-systeme-l-en-tete-entier-ses-trois-boutons`](016-le-plein-ecran-du-systeme-l-en-tete-entier-ses-trois-boutons.md) ajoutaient une manière
de voir l'en-tête, d'où DEC-281) ; la fonction `unsafe` FW17 suit DEC-086 : son dossier est 17.9, et l'inscription
de la crate dans `tools/frontieres-autorisees.txt` reste à l'agent qui conduit, au départ de `win32-pont-langue`.
**Le lot `win32-pont-langue` attend en plus la validation du amendement [`014-les-surfaces-du-systeme-dec-275`](014-les-surfaces-du-systeme-dec-275.md)**, dont il prend la crate-frontière de
Windows ; les demandes D1 et D2 de 17.14 sont portées à cette même validation.

**17.0 Sources lues le 2026-12-03** (aucune requête n'a porté le nom du projet, du moteur ni du mainteneur ; un fil
de forum n'est jamais une source d'autorité, même quand un ingénieur d'Apple y répond : LS6 et LS17 sont des
indices, et aucun choix ne tient sur eux seuls) :

| Repère | Source | Adresse |
|--------|--------|---------|
| LS1 | Apple, la clé `CFBundleLocalizations` : « The localizations handled manually by your app » (macOS 10.0 et suivants) : les langues d'une application dont les mots sont dans son code, pas dans des dossiers `.lproj` | https://developer.apple.com/documentation/bundleresources/information-property-list/cfbundlelocalizations |
| LS2 | Apple, `CFBundleDevelopmentRegion` : « The system uses this key as the language if it can't locate a resource for the user's preferred language » ; un identifiant de langue (`en`, `pt-BR`, `zh-Hans`) | https://developer.apple.com/documentation/bundleresources/information-property-list/cfbundledevelopmentregion |
| LS3 | Apple, `CFBundleAllowMixedLocalizations` : « whether the bundle supports the retrieval of localized strings from frameworks » | https://developer.apple.com/documentation/bundleresources/information-property-list/cfbundleallowmixedlocalizations |
| LS4 | la source ouverte de CoreFoundation (`swift-corelibs-foundation`, commit `f8e09f2a`) : `CFBundle_Locale.c` l. 823 à 835, une bibliothèque du système (AppKit) prend sa langue **dans la liste de l'application** (ses langues déclarées par `CFBundleLocalizations` et ses dossiers `.lproj`, croisées avec les langues de la personne), sauf `CFBundleAllowMixedLocalizations` ; l. 946 à 1000, une application qui ne déclare aucune langue tombe sur sa langue de développement, puis sur `en` ; l. 581 à 617, la liste des langues de la personne est lue **une fois par processus** et gardée ; `CFRuntime.c` l. 1235 à 1238, l'argument de lancement `-AppleLanguages` est lu au démarrage ; `CFBundle_Main.c` l. 30 à 60, un programme hors paquet prend ses propriétés dans la section `__TEXT,__info_plist` de son exécutable. **La CoreFoundation livrée avec macOS n'est plus publiée** : ce comportement explique exactement les captures, il reste prouvé par l'essai 3 | https://github.com/swiftlang/swift-corelibs-foundation/blob/f8e09f2abbd31afebf9fda438c2a958834e24573/Sources/CoreFoundation/CFBundle_Locale.c ; `…/CFRuntime.c` ; `…/CFBundle_Main.c` (même commit) |
| LS5 | Apple, aide de macOS 27, « Change the language your Mac uses » : Réglages Système › Général › Langue et région › Applications, une langue par application ; « If the app is open, you may need to quit and then reopen it to see the change » | https://support.apple.com/guide/mac-help/change-the-language-your-mac-uses-mh26684/mac |
| LS6 | forum des développeurs d'Apple, fil 718512 (réponse d'un ingénieur d'Apple, octobre 2022 ; un indice, pas une autorité) : « `AppleLanguages` is an implementation detail, not something that's considered API » ; « there is no supported mechanism for your app to change its own language. That setting is the preserve of the user » | https://developer.apple.com/forums/thread/718512 |
| LS7 | Apple, `UserDefaults.argumentDomain` : les valeurs données sur la ligne de lancement, volatiles, « reset with each app launch », passent devant les réglages de l'application ; Apple, « Testing localizations when running your app » : l'outil de développement lance une application dans une langue choisie (option « App Language ») | https://developer.apple.com/documentation/foundation/userdefaults/argumentdomain ; https://developer.apple.com/documentation/xcode/testing-localizations-when-running-your-app |
| LS8 | le guide de l'édition 2024 de Rust : `link_section` est un attribut `unsafe` ; Cargo : `cargo::rustc-link-arg-bins` passe un argument à l'éditeur de liens pour les seuls programmes (un argument par ligne, `-C link-arg`), `cargo::rerun-if-changed` borne la relance du script ; clang de la machine (`clang --help`, lu le 2026-12-03) : « -Xlinker <arg> Pass <arg> to the linker », « -Wl,<arg> Pass the comma separated arguments in <arg> to the linker » ; l'insertion d'une liste de propriétés dans un programme nu se fait par `-sectcreate __TEXT __info_plist <fichier>` (forum de CMake ; la crate `embed_plist` le fait par un `link_section`) | https://doc.rust-lang.org/edition-guide/rust-2024/unsafe-attributes.html ; https://doc.rust-lang.org/cargo/reference/build-scripts.html ; https://discourse.cmake.org/t/how-to-embed-info-plist-in-a-simple-mac-binary-file/512 ; https://docs.rs/crate/embed_plist/latest/source/src/lib.rs ; `clang --help` |
| LS9 | Microsoft, « User Interface Language Management » (mise à jour le 2025-03-11) : le chargeur de ressources du système essaie dans l'ordre les langues du fil, **celles du processus** (au plus cinq, posées par `SetProcessPreferredUILanguages`), celle de la personne, celle du système ; une langue n'est servie que si ses ressources sont installées ; Microsoft, `SetProcessPreferredUILanguages` : à appeler « as soon as possible after launch », vide la liste avec un tampon nul | https://learn.microsoft.com/en-us/windows/win32/intl/user-interface-language-management ; https://learn.microsoft.com/windows/win32/api/winnls/nf-winnls-setprocesspreferreduilanguages |
| LS10 | la recherche du dossier de FW17, faite le 2026-12-03 (17.9) : `windows` 0.62.2, source du cache : `pub unsafe fn SetProcessPreferredUILanguages` (`src/Windows/Win32/Globalization/mod.rs` l. 1049) ; `windows-sys` : des liaisons brutes, toutes `unsafe` par construction ; `winsafe`, liste de tous ses éléments : seule `InitMUILanguage` ; **`sys-locale` 0.3.2** (publiée le 2024-11-01, MIT OR Apache-2.0, 15 072 octets, environ 49 millions de téléchargements ; source de la crate lue) : `get_locales()`, **sûre**, lit sous Windows la liste des langues de la personne par `GetUserPreferredUILanguages` (`src/windows.rs` l. 13 à 40, l'`unsafe` dans la crate), sans dépendance sous Windows (ses propres déclarations, `src/windows_sys.rs`) ; elle ne pose ni ne lit les langues du processus ; recherches de crates.io « SetProcessPreferredUILanguages » (aucun résultat), « preferred ui language » (`tauri-kit-locale` 0.35.3, 250 téléchargements, d'après sa description une lecture seule), « ui language windows », « mui language » (rien qui serve) | https://docs.rs/winsafe/latest/winsafe/all.html ; https://crates.io/crates/sys-locale ; https://docs.rs/crate/sys-locale/0.3.2/source/src/windows.rs ; https://crates.io/api/v1/crates?q=SetProcessPreferredUILanguages ; https://crates.io/api/v1/crates?q=preferred%20ui%20language |
| LS11 | le portail du bureau, « File Chooser », version 4 de l'interface : aucune option de langue ; l'application donne le titre, le libellé du bouton d'acceptation, les noms des filtres et des choix ; la boîte est dessinée par le programme du portail, un autre processus | https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.FileChooser.html |
| LS12 | `rfd` 0.18.0, source du cache : sous macOS, les boutons d'une alerte non personnalisée sont écrits en anglais par la crate (« OK », « Cancel », « Yes », « No » : `src/backend/macos/message_dialog.rs` l. 43 à 47 ; de même `src/backend/gtk4.rs` l. 325 à 336), jamais par le système ; **`rfd` lance `zenity` lui-même** (`src/backend/linux/zenity.rs` l. 39 à 43, `Command::new("zenity")`, sans moyen de lui donner un environnement) ; `muda` 0.21.2, source du cache : une rangée prédéfinie donnée sans texte prend un texte anglais de la crate (« Hide Others », « Show All », « Services », « Quit »… : `src/items/predefined.rs` l. 434 à 487) | (cache de la machine) |
| LS13 | Google, aide de Chrome : sous macOS, « Chrome will automatically display in the default system language for your Mac » ; sous Windows, un choix de langue dans Chrome, qui demande de le relancer ; `Google Chrome.app` 158.0.8127.107 de la machine : 55 dossiers `.lproj` | https://support.google.com/chrome/answer/173424 |
| LS14 | Godot : la liste de propriétés de son éditeur ne déclare que `CFBundleDevelopmentRegion` « English » (`misc/dist/macos_tools.app/Contents/Info.plist`, commit `a98fd89c1d46` de sa branche principale) ; la langue de l'éditeur reste marquée « relance nécessaire », le changement à chaud étant incomplet (ticket 104574, Godot 4.5) | https://github.com/godotengine/godot/blob/a98fd89c1d46/misc/dist/macos_tools.app/Contents/Info.plist ; https://github.com/godotengine/godot/issues/104574 |
| LS15 | les applications de la machine, lues par `PlistBuddy` : Blender 5.2.1 (aucune clé de langue, aucun `.lproj` ; de même sa liste de propriétés publiée, commit `e8a26b360457`), WebStorm 2025.3.6 et Android Studio 2026.1 (anglais seul, un `en.lproj`), Firefox 151.0.2 (un seul `.lproj`, celui de sa version), Safari 27.0 (45 `.lproj`) ; l'éditeur du moteur étudié, 5.8.3 (langue de développement « English », aucune liste, aucun `.lproj` ; la langue de ses propres mots change à chaud, lu dans son source). **Ce que ces applications montrent à l'écran est déduit de leur liste de propriétés et de LS4, non regardé** | https://projects.blender.org/blender/blender/src/commit/e8a26b360457/release/darwin/Blender.app/Contents/Info.plist |
| LS16 | Electron : `app.getLocale` ; une discussion de sa demande de fusion n° 36035 (pas une source d'autorité) : sous macOS, la langue d'une application Electron est bornée à ses dossiers `.lproj` | https://www.electronjs.org/docs/latest/api/app ; https://github.com/electron/electron/pull/36035 |
| LS17 | Apple, aide de macOS 27, « Tile windows on Mac » : le menu qui vient quand on tient le pointeur sur le bouton vert ; les mêmes entrées au menu Fenêtre ; forum des développeurs d'Apple, fils 768960 et 805041 (des indices) : AppKit ajoute de lui-même des entrées au menu qu'il prend pour Édition (dictée, émojis, et depuis peu « Remplissage automatique » et « Outils d'écriture ») | https://support.apple.com/guide/mac-help/tile-app-windows-mchl9674d0b0/mac ; https://developer.apple.com/forums/thread/768960 ; https://developer.apple.com/forums/thread/805041 |
| LS18 | la machine de mesure (macOS 27.0, 26A428) : AppKit porte nos quinze langues (`ar`, `de`, `en`, `es`, `fr`, `hi`, `id`, `it`, `ja`, `ko`, `pt_BR` et `pt_PT`, `ru`, `tr`, `vi`, `zh_CN`, `zh_TW` et `zh_HK`) ; la langue de la personne : `fr-FR` | (lu sur la machine) |
| LS19 | ouvrir Réglages Système sur Langue et région : l'adresse `x-apple.systempreferences:com.apple.Localization-Settings.extension`, employée par des scripts publiés (des indices ; Apple ne documente pas ces adresses, d'où un réglage, 17.8) ; la page de manuel `open(1)` de la machine : « The open command opens a file (or a directory or URL), just as if you had double-clicked » ; `objc2-app-kit` 0.3.2 : `NSWorkspace::openURL` est sûre (`src/generated/NSWorkspace.rs` l. 58), mais son option `NSWorkspace` serait neuve dans le graphe (winit 0.30.13 prend `objc2-app-kit` 0.2.2 ; ni `rfd`, ni `muda`, ni `t3dd_metal_bridge` ne l'allument) et allume treize options d'`objc2-foundation` et `bitflags` (17.13 (11)) | https://macscripter.net/t/script-system-settings-to-another-language/76538 ; https://gist.github.com/rmcdongit/f66ff91e0dad78d4d6346a75ded4b751 ; `man 1 open` |
| LS20 | GNU gettext, « The LANGUAGE variable » : `LANGUAGE` passe devant `LC_ALL` et `LANG` pour les messages, et « is ignored if the locale is set to 'C' » ; le manuel de la glibc : l'ordre `LANGUAGE`, `LC_ALL`, `LC_xxx`, `LANG` ; le ticket 12963 de sourceware (un indice) : `LC_ALL` posé à une langue passe en pratique devant `LANGUAGE` | https://www.gnu.org/software/gettext/manual/html_node/The-LANGUAGE-variable.html ; https://ftp.gnu.org/old-gnu/Manuals/glibc-2.2.3/html_node/libc_128.html ; https://sourceware.org/bugzilla/show_bug.cgi?id=12963 |
| LS21 | les autres plateformes : Android, « Per-app language preferences » (depuis Android 13 : la liste des langues de l'application déclarée par `localeConfig`, le choix par application dans les réglages du système, et `LocaleManager.setApplicationLocales`, par lequel l'application pose elle-même sa langue, « automatically sync with system settings ») ; Apple, la session 403 de la WWDC 2019 (le choix d'une langue par application sous iOS et iPadOS, dans Réglages) et `UIApplication.openSettingsURLString` (ouvre la page de l'application dans Réglages) | https://developer.android.com/guide/topics/resources/app-languages ; https://developer.apple.com/wwdc19/403 ; https://developer.apple.com/documentation/uikit/uiapplication/opensettingsurlstring |
| LS22 | la seconde lecture de conformité, le 2026-12-03, sur la machine de mesure (macOS 27.0, 26A428) : un programme nu avec, dans sa section `__TEXT,__info_plist`, les seules clés `CFBundleDevelopmentRegion` et `CFBundleLocalizations` (sans identifiant), lancé avec `-AppleLanguages (<x>)` : **les deux clés suffisent à AppKit** ; déclaré `pt`, `zh` : `pt-PT` → application `pt`, AppKit **`pt_BR`** ; `zh-Hant-TW` et `zh-Hant-HK` → **`en`** (ou la langue suivante de la personne) ; déclaré `pt`, `pt-PT`, `zh-Hans`, `zh-Hant` : `pt-BR` → `pt` et `pt_BR` ; `pt-PT` → `pt-PT` et `pt_PT` ; `zh-Hans-CN` → `zh-Hans` et `zh_CN` ; `zh-Hant-TW`, `zh-Hant-HK` et la liste (`zh-Hant-TW`, `ja`) → `zh-Hant` et `zh_TW` ; `es-419`, `fr-CA`, `nl` → `es`, `fr`, `en` (AppKit de même) | `.claude/worktrees/comptes-rendus/conformite/presentation-amendement-17-langue-conformite-2-2026-12-03.md` |
| LS23 | Cargo, le résolveur d'options de version 2 (le dépôt est en version 3, qui ne change que le choix des versions de Rust) : les dépendances de construction ne partagent pas leurs options avec les dépendances ordinaires ; une dépendance de construction prise avec `default-features = false` ne tire donc pas ce que tirent les options par défaut de la même crate prise ailleurs | https://doc.rust-lang.org/cargo/reference/resolver.html |

**17.1 La cause.** Le menu du bouton vert, ses entrées en plein écran, et tout ce qu'AppKit écrit dans notre fenêtre,
sont dessinés **par AppKit, dans notre processus**, dans la langue que le système a choisie **pour notre
application** : la première des langues de la personne que l'application déclare (LS4). L'éditeur n'en déclare
aucune : le paquet de `--app-bundle` (`examples/p2-apercu/src/bundle.rs` l. 18 à 35 ; **toutes les citations du
code de l'éditeur dans cet amendement sont lues au même commit, `28cb2ecf`, la tête de la branche `apercu/relecture`**) n'a ni
`CFBundleLocalizations` ni `CFBundleDevelopmentRegion` ni dossier `.lproj`, et le programme nu n'a aucune liste de
propriétés : le système tombe sur l'anglais (LS4, l. 946 à 1000). Le Finder déclare ses langues : il parle
français. **Deux défauts de plus, dans l'éditeur** : (1) il lit « la langue du système » dans les variables
`LC_ALL`, `LC_MESSAGES`, `LANG`, puis par un programme lancé à l'ouverture (`/usr/bin/defaults read -g AppleLocale` :
`src/labels.rs` l. 101 à 111 et 190 à 196) ; `AppleLocale` est **la région** (les formats), pas la langue, et un
terminal pose `LANG` selon ses propres préférences : une personne réglée en anglais avec la région France a nos mots
en français et ceux du système dans une autre langue ; et l'ouverture attend un programme. (2) Deux bibliothèques
écrivent des mots anglais à la place du système (LS12) : `rfd` pour les boutons d'une alerte non personnalisée, sous
macOS et sous GTK ; `muda` pour une rangée prédéfinie sans texte. L'éditeur n'en emploie aucune aujourd'hui
(`asks.rs` l. 72 donne ses boutons, `sysmenu.rs` n'a que des séparateurs prédéfinis) : la règle de 17.3 empêche
qu'elles reviennent.

**17.2 Tout ce que le système dessine pour l'éditeur.** « Notre processus » : le système le dessine avec les
langues que nous lui donnons ; « un autre processus » : le système le dessine dans la langue de la session, que
nous ne choisissons pas (17.3 (3)).

| Ce que voit la personne | macOS | Windows | Linux X11 et Wayland |
|-------------------------|-------|---------|----------------------|
| le menu du bouton vert (hors plein écran : déplacer, remplir, plein écran ; en plein écran : quitter le plein écran, placer à gauche, à droite) ; le menu d'ancrage au survol du bouton agrandir | AppKit, notre processus (LS17) | l'interpréteur du bureau, **un autre processus** (DS7) `[à vérifier au lot win32-pont-langue]` | aucun |
| le menu de la fenêtre du système (Alt+Espace, clic droit sur le titre) | sans objet | le système, notre processus (DS27) : les langues du processus (LS9) | le gestionnaire de fenêtres ou le compositeur (`show_window_menu`), **un autre processus** |
| les entrées qu'AppKit ajoute de lui-même : au menu qu'il prend pour Édition (dictée, émojis, remplissage automatique, outils d'écriture), au menu Fenêtre s'il lui est donné (liste des fenêtres, disposition, tout ramener au premier plan) | AppKit, notre processus (LS17) ; si elles viennent dans nos menus aujourd'hui `[à vérifier au lot]` (aucune capture ne les montre) | sans objet | sans objet |
| les rangées de nos menus, le menu de l'application (À propos, Quitter) | nos mots (`shell::MENUS`, `labels.rs`) ; **jamais le texte par défaut de `muda`** (17.3 (2)) | idem (question 13) | idem (question 13) |
| les boutons d'une alerte | **nos mots** : `rfd` ne laisse pas le système les écrire (LS12) | la boîte du système : ses boutons dans les langues du processus ; nos mots exigent la boîte de tâche (14.6, 14.13) | nos alertes (14.6) ; l'alerte par `zenity` (`system_ui.alert.linux = zenity`, 14.6) est lancée par `rfd` : **la langue de la session** (17.6) |
| les boîtes « ouvrir, enregistrer, choisir un dossier » : boutons, barre latérale, colonnes | AppKit, notre processus pour une application hors bac à sable ; dans un service du système pour une application en bac à sable `[à vérifier au lot]` ; le titre est à nous | la boîte commune, notre processus : les langues du processus (LS9) `[à vérifier au lot win32-pont-langue]` | le portail : **un autre processus**, aucune option de langue (LS11) ; sans portail, `zenity` : la langue de l'éditeur s'il est lancé par notre code, celle de la session s'il l'est par `rfd` (17.6) |
| le bandeau d'une notification : son texte est à nous ; ses boutons du système (options, fermer) | le centre de notifications, **un autre processus** | l'interpréteur du bureau, **un autre processus** | le service de notifications, **un autre processus** |
| les bulles du système (FA9, FW12) | nos mots, aucun mot du système | idem | nos bulles |
| la description des rôles que lit un lecteur d'écran (« bouton », « case à cocher ») | AppKit la fournit dans notre processus `[à vérifier au lot]` ; la voix est celle de la personne | le lecteur d'écran, **un autre processus** | idem |
| la saisie : fenêtre des candidats d'une méthode de saisie, palette des émojis, dictée | **un autre processus** | idem | idem |
| le correcteur | sans objet : nos champs sont à nous, aucun n'emploie le correcteur du système | idem | idem |
| le nom de l'application dans la barre de menus | « Trillion3D » dans le paquet ; « p2-apercu » pour le programme nu, qui ne reçoit que ses langues (17.4) | sans objet | sans objet |
| un message d'erreur que le système nous rend et que nous montrons (une lecture de fichier refusée) | **nos mots** et le code du système entre parenthèses (le texte de la bibliothèque C n'est pas traduit) | idem | idem |

**Les autres plateformes** (DEC-142, DEC-148 ; écrites ici, chacune bloquée tant que son hôte n'existe pas, sans
lot dans cet amendement ; demande en 17.14). **iOS et iPadOS** : les mêmes clés que macOS (17.4) dans le paquet ; la
personne choisit la langue de l'application dans Réglages (LS21) ; la même règle que la réponse à la question 20 :
le système décide, l'écart est dit, et le bouton ouvre la page de l'application dans Réglages
(`UIApplication.openSettingsURLString`, documentée, LS21). **Android** (13 et suivants) : la liste des quinze langues
déclarée par `localeConfig` ; **là, on peut faire mieux que sous macOS** : une langue choisie dans l'éditeur ou le
jeu est posée au système par `LocaleManager.setApplicationLocales`, qui tient la même valeur que les réglages du
système (LS21) : les textes du système suivent, sans écart ; sous Android 12 et avant, ce qu'offre la bibliothèque
de compatibilité, à établir au même lot. **Son propriétaire est ce design** (mineur 6 de la sixième conformité) : la
frontière d'Android, `t3dd_android_bridge`, est la sienne (lot `android-pont-L1`). **L'exigence que l'amendement
futur devra tenir** : 17.3 (1), les textes que le système dessine dans notre processus dans la langue de nos mots,
à l'ouverture et à chaque changement de la langue de l'hôte, une langue choisie étant posée par l'identifiant de la
table de l'hôte (D2) ; ce qui se fait quand la langue est laissée au « système » n'est pas décidé ici, aucun lot de
cet amendement ne codant la pose. **Deux faits connus** (LS21) : quand rien n'est posé, l'application suit toute la
liste des langues du système, sans rien qui la borne à nos langues (`localeConfig` ne fait que remplir la liste de
l'application dans les réglages d'Android) ; une langue posée s'inscrit dans les réglages d'Android comme le choix
de la personne pour l'application. **Une piste** `[à vérifier]` : au « système », ne poser la langue de nos mots que
si la première langue du système n'est pas dans la table, la langue du système étant lue par
`LocaleManager.getSystemLocales` (Android 13), pour que notre pose ne fige pas cette lecture ; l'amendement futur
dira aussi quand retirer la pose (quand la première langue du système revient dans la table), et comment un choix
fait dans les réglages d'Android se distingue de la nôtre. L'activité reçoit elle-même le changement de configuration, sans être recréée (LS21 : sinon le système la
recrée) ; `LocaleManager` est une interface Java : le moyen de l'appeler depuis la frontière, et s'il demande un
`unsafe` (son dossier, DEC-083), `[à vérifier à ce lot]`. **Aucun lot dans cet amendement** : la pose entre dans la
frontière d'Android par un amendement de ce design quand l'hôte d'Android s'écrit (DEC-142 : écrite, bloquée sans
l'hôte). **L'essai à écrire au lot de l'amendement qui portera la pose**, `app_locales_follow_the_host_language` (sur un appareil ou un émulateur,
à la porte) : après la pose de `de`, la relecture des langues de l'application (`getApplicationLocales`) rend `de`,
et les textes du système dans notre processus sont en allemand ; le cas du « système » suit ce que l'amendement
futur décidera (fautes : la pose oubliée au changement ; une langue hors de la table posée). **Consoles** : la langue est celle que le
kit de la console donne au jeu ; aucun choix par application connu ; la règle 17.3 (2) vaut (nos mots, jamais ceux
d'une bibliothèque) ; le reste est écrit et bloqué jusqu'au kit (`ShellBackend` du kit, 14.6). **Apple TV et
casque d'Apple** : reportés (DEC-256).

**17.3 La règle.** (1) **Tout ce que le système dessine dans notre processus parle la langue de l'éditeur**, sur
toutes les plateformes : l'application déclare ses langues au système (17.4), lit « la langue du système » là où le
système la choisit pour elle (17.5), et, sous Windows et Linux, lui demande la langue de l'éditeur, qu'elle soit
choisie par la personne ou laissée au « système » (17.6 : une seule règle pour une même valeur) ; **sous macOS, le Mac décide** (question 20, option 3) : quand la personne a choisi dans
l'éditeur une autre langue que celle que le Mac donne à l'éditeur, les textes du système gardent celle du Mac,
l'écart est dit et un bouton mène à Réglages Système (17.6). (2) **Aucun mot à l'écran ne vient du défaut d'une
bibliothèque** : chaque bouton d'alerte et chaque rangée prédéfinie reçoivent nos mots, de la table de
`labels.rs` ; une seule fonction de l'éditeur construit les boutons d'une alerte et elle n'a pas de variante sans
nos mots ; la barre ne crée aucune rangée prédéfinie sans texte, hors séparateur. (3) **Ce qu'un autre processus
dessine parle la langue de la session** (et sous Linux, ce que `rfd` lance) : nous ne la changeons pas (le système
ne l'offre pas, LS11, LS12) ; l'écart est **dit** par `preview.language.status` (17.8) quand la langue de l'éditeur
diffère, jamais caché. (4) **Une seule liste** : la table des langues de l'éditeur (`languages.rs`, 17.4, 17.10 : le
code, **le ou les identifiants pour le système**, sous la forme d'Apple (`zh-Hant`, 17.4), et le nom de chaque langue
dans sa propre langue) ; la déclaration, la lecture, la liste de la fenêtre Réglages (`sample_data.rs` l. 125 à 141
la prend de là, au lieu de sa copie) et les noms de la phrase de 17.7 en sont tirés, rien n'est écrit deux fois.
Les formes de Windows (`zh-TW`) et de gettext (`zh_TW`) que demande 17.6 ne sont pas dans la table de l'éditeur,
qui ne tourne que sous macOS et ne les lit pas : dans le moteur, la table d'un hôte les porte, dans la forme que
décide D2, et celle de l'éditeur les gagne à son passage au service (17.14, D1 (6), D2 (1), D4).

**17.4 Ce que l'application déclare** (macOS ; Windows et Linux n'ont aucune déclaration de ce genre pour un
programme non empaqueté : la langue s'y demande, 17.6). **Les quinze langues** de la table, en
`CFBundleLocalizations`, sous **leurs identifiants pour le système** : une colonne de la table, qui en porte un ou
plusieurs par langue, tous rapportés aux mêmes mots (`fr`, `en`, `de`, `es`, `hi`, `id`, `it`, `ja`, `ko`, `ru`,
`tr`, `vi`, `ar` ; **pour le portugais `pt` et `pt-PT`, pour le chinois `zh-Hans` et `zh-Hant`** : dix-sept
identifiants pour quinze langues). C'est ce que tient la réponse du mainteneur à la question 21 (« La variante
proche », option 1) : une personne en portugais du Portugal ou en chinois traditionnel voit nos mots les plus
proches (ceux du Brésil, « Arquivo » ; en caractères simplifiés, « 文件 ») et les textes du Mac dans sa variante.
**Mesuré** (LS22) : `pt` et `zh` seuls ne la tenaient pas (le chinois traditionnel tombait sur l'anglais, le
portugais du Portugal avait AppKit en portugais du Brésil) ; ce jeu la tient (`pt_PT` et `zh_TW` chez AppKit, nos
mots portugais ou chinois). Une variante qu'aucun identifiant ne nomme suit la règle du système : la plus proche
des déclarées, sinon la langue suivante de la personne (`zh-Hant-HK` → `zh-Hant`, mesuré) ; **la langue de
développement**, `CFBundleDevelopmentRegion`, est celle de repli de la table (`FALLBACK`, l'anglais aujourd'hui,
`en`), lue de la table et non écrite à part. `CFBundleAllowMixedLocalizations` n'est pas posée (17.13 (1)). **Le
paquet** (`--app-bundle`) porte les propriétés d'aujourd'hui plus ces deux clés. **Le programme nu** (`cargo run`,
les essais, `target/release/p2-apercu`) ne porte **que ces deux clés** (M1) : **aucun identifiant**, ni nom, ni clé
de paquet. Ainsi le programme nu reste, pour le système, un programme sans paquet : la garde des notifications de
14.10 (« sans paquet », lue sur l'identifiant du paquet principal, DS10) le voit toujours sans paquet et n'appelle
jamais le centre de notifications (aucun plantage possible ; l'essai `notification_without_bundle_never_calls_the_center`
ne change pas, et l'essai 1 vérifie qu'aucun identifiant n'est mis) ; ses préférences du système, l'état des
fenêtres gardé par le système et les autorisations (qui suivent l'identité et la signature du programme) restent
ceux d'aujourd'hui. Le script de construction de l'éditeur écrit la liste du programme nu dans son dossier de sortie
et la donne à l'éditeur de liens par `-sectcreate __TEXT __info_plist <fichier>` (LS8), **chaque morceau passé
seul**, précédé de `-Xlinker` : huit lignes `cargo::rustc-link-arg-bins=`, une par argument (`-Xlinker`,
`-sectcreate`, `-Xlinker`, `__TEXT`, `-Xlinker`, `__info_plist`, `-Xlinker`, `<fichier>`), et non
`-Wl,-sectcreate,…`, qui couperait le chemin du dossier de sortie à chacune de ses virgules ;
**seulement quand la cible est macOS** (`CARGO_CFG_TARGET_OS`, lu et décidé par `build.rs` lui-même, seul à
l'employer ; vu par le critère de fin du lot, 17.10) ; ailleurs il n'écrit rien et ne passe rien ; `cargo::rerun-if-changed` pour `build.rs`,
`src/languages.rs` et `src/app_facts.rs` seuls ; **aucun `unsafe`** (un `link_section` en demanderait un, LS8 ; 17.13 (3)). Le manifeste
de l'éditeur porte la clé `build-script = "docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md#15. Amendements"` dans `[package.metadata.t3dd]`
(DEC-094 : le titre de la section qui porte cet amendement, celui que lit `dev.crate_graph.check`). **Les deux
fichiers que le script lit par `#[path]` ne portent que ce que le script et l'éditeur emploient tous deux** (moyen 1
de la sixième conformité : `tools/check.sh` refuse un avertissement, et la règle 07 tout code sans appelant ;
aucun `#[expect(dead_code)]`) : **`src/languages.rs`** (neuf), des données seulement, sans fonction : la table, une
ligne par langue (son code, ses identifiants d'Apple, un ou plusieurs, son nom dans sa propre langue), et la langue
de repli ; le script n'en lit que les identifiants et le repli, l'éditeur tout ; chaque ligne est un n-uplet, non
une structure, parce que le compilateur signale le champ d'une structure qu'un côté ne lit pas et pas la colonne
d'un n-uplet (vérifié le 2026-12-03 avec `rustc`, édition 2024 : « fields `code` and `name` are never read » pour la
structure, rien pour le n-uplet) ; **`src/app_facts.rs`** (neuf), une seule fonction, pure, que les deux côtés
appellent : la liste de propriétés entière, avec ses deux clés de langue faites des identifiants et du repli
**que l'appelant lui donne en arguments** (elle ne lit pas la table elle-même : l'éditeur et le script lui passent
ceux de `languages.rs`, un jeu ceux de la table de son projet, D4 (2)), plus les clés que l'appelant lui donne
(celles du paquet, que `bundle.rs` écrit comme aujourd'hui ; aucune pour le programme nu). Le
choix de l'argument de l'éditeur de liens, que seul le script emploie, reste dans `build.rs`. Les deux fichiers
n'ont aucune dépendance : aucune dépendance de construction ni crate de plus. Leurs deux lignes `mod` dans
`src/main.rs` sont sous `#[cfg(target_os = "macos")]`, comme toutes les autres : l'éditeur ne compile que sous
macOS (hors de macOS, `main` dit qu'il ne tourne que sous macOS et s'arrête) ; le script, lui, les lit sur toute
machine et décide en cours d'exécution d'après `CARGO_CFG_TARGET_OS` : rien n'y reste sans appelant. Le second preneur de
`app_facts.rs` sera le paquet d'un jeu livré, qui la prend sans copie avec les langues de son projet (17.14, D4
(1)) : le fichier passe dans `t3dd_bundle`, sans dépendance ; l'éditeur le prend par sa dépendance à cette crate,
et son script par un `#[path]` vers le même fichier, ce qui garde le script sans dépendance de construction et C-1
inchangé, sa ligne `cargo::rerun-if-changed` suivant le fichier à son nouveau chemin (un chemin absent serait tenu
pour changé, et relancerait le script à chaque construction) ; le service du moteur n'en a pas besoin (il n'écrit aucune liste de propriétés). Effets attendus, chacun vu par
l'essai : le menu du bouton vert, les boîtes et les entrées d'AppKit suivent ; la liste « Applications » de Langue
et région peut proposer l'éditeur avec ses quinze langues (LS5) `[à vérifier au lot]` : **c'est la voie** par
laquelle la personne donne, sous macOS, une autre langue aux textes du système (question 20, option 3 ; 17.6), et
que 17.5 lit. **Le programme nu n'y entre pas** `[à vérifier au lot, par une passe à la main]` : la liste prend des
applications, et un programme sans paquet n'en est pas une ; 17.6 dit ce qu'il montre alors.

**17.5 « La langue du système »** (le défaut de `editor.language`, `editeur.md` §9 ; §3.8 « celle du système »),
lue **une fois, à l'ouverture**, comme le système la lit pour lui (LS4, l. 581 à 617) : nos mots et les siens partent
donc de la même langue. **macOS** : la première des langues que le système a choisies pour notre application
(`NSBundle::mainBundle().preferredLocalizations()`, sûre dans `objc2-foundation` 0.3.2, `src/generated/NSBundle.rs`
l. 392 ; options `NSBundle` (aucune dépendance de plus) et `NSArray` (`bitflags`, déjà dans le graphe) sur la crate
déjà prise, MIT), rapportée à la table par son identifiant ; elle tient compte de la langue donnée à l'éditeur dans
Réglages Système et de nos quinze langues. Ni `LANG`, ni `AppleLocale`, ni programme lancé (17.1). **Windows** : la
première des langues de la personne qui est dans la table, par son identifiant puis par sa langue seule ; la liste
est lue par `sys-locale` (`get_locales`, sûre, LS10 ; 17.9). **Linux** : l'ordre de gettext (LS20) : si la langue
des messages (`LC_ALL`, sinon `LC_MESSAGES`, sinon `LANG`) est `C` ou `POSIX`, ou absente, **la langue de repli,
sans lire `LANGUAGE`** (gettext l'ignore alors : nos mots et ceux d'un programme que nous lançons restent
d'accord, mineur 4) ; sinon `LANGUAGE` (sa liste, séparée par des deux-points, la première qui est dans la table),
puis `LC_ALL`, `LC_MESSAGES`, `LANG` (aujourd'hui `LANGUAGE` n'est pas lue).
**Où vit la lecture.** **Dans l'éditeur, macOS seulement** (`editeur-langues-systeme`) : l'éditeur ne tourne que
sous macOS ; l'identifiant que rend le Mac est l'un des nôtres (il choisit parmi ceux que l'éditeur déclare, LS4),
et se rapporte à la table par un simple regard dans sa colonne d'identifiants (`src/labels.rs`, à côté de la lecture,
essai 9), compilé sous macOS seulement, comme tout l'éditeur. **Si le lot de la lecture de D2 est fusionné avant
le départ d'`editeur-langues-systeme`**, l'éditeur n'écrit ni cette lecture ni ce regard : il appelle ceux de D2
(D2 (1)), par sa dépendance à la crate que D2 choisit (`t3dd_platform`, qu'il a déjà sous macOS, sinon une ligne
de plus dans le `Cargo.toml` du lot), en lui passant sa table dans la forme que D2 décide ; l'essai 9 n'est alors pas écrit, ses cas
étant ceux de D2 (5). **Sinon**, les deux écritures coexistent pour un temps borné : de la fusion du lot de D2
jusqu'au passage de l'éditeur au service (D1 (6)), qui retire celle de l'éditeur et son essai 9. **Dans le moteur** (pour tout hôte
fenêtré, jeu compris, et pour l'éditeur quand il passera au service) : les lectures de Windows et de Linux, et le
rapport d'une langue de la personne à la table (par l'identifiant, puis par la langue seule, la région et le
codage retirés), ne sont pas écrits ici ni dans l'éditeur, qui ne les appelle pas : ils s'écrivent une fois, là où
ils sont appelés d'abord, et sont demandés, avec ce qu'ils doivent tenir et leurs cas, aux designs qui possèdent
chaque mécanisme (17.14 : D2 pour la lecture, son rapport, la table d'un hôte et les faits ; D1 pour le service de
`system_ui` et la règle des variantes ; D4 pour la table d'un jeu ; voie choisie à la cinquième conformité,
17.13 (16)).

Une langue hors de la table donne la langue de repli, à nous comme au système (macOS : le système fait de même,
LS4). Si la personne change la langue de son système pendant la séance, ni nos mots ni ceux du système ne bougent
avant le prochain lancement : les deux restent d'accord.

**17.6 Quand la personne choisit une autre langue que celle du système** (`editor.language` posé dans la fenêtre
Réglages, ou `--language` à la ligne de lancement, qui en est la valeur de séance). **Nos mots** : aussitôt, comme
aujourd'hui (`follow_language`, `app.rs` l. 3597). **Les textes du système** :

- **macOS : le Mac décide** (question 20, réponse du mainteneur du 2026-12-03, « Laisser le Mac décider »,
  option 3). Les textes du système suivent **la langue que le Mac donne à l'éditeur** : celle de la liste
  « Applications » de Réglages Système › Général › Langue et région si la personne y a mis l'éditeur, sinon la
  première de ses langues que l'éditeur déclare (17.4, 17.5). Le système la lit au démarrage et la garde pour tout
  le processus (LS4, LS5) : un changement dans Réglages Système prend effet au lancement suivant, comme le dit l'aide
  d'Apple. **L'éditeur ne se rouvre jamais de lui-même, ne passe aucun argument de langue au système et n'écrit rien
  dans les réglages du système.** Quand `editor.language` diffère de la langue que le Mac a donnée à l'éditeur à
  l'ouverture (17.5), la fenêtre Réglages le dit sous la ligne de la langue (la phrase de 17.7, qui donne toujours le
  chemin à suivre) et offre **« Ouvrir Réglages Système »** (`preview.language.open_system_settings`, 17.8) : la
  commande lance `/usr/bin/open` avec l'adresse du réglage `editor.language.system_settings_address` (LS19 ; un
  programme lancé sans l'attendre, `Command::spawn`, sûr ; sa fin relevée par `Child::try_wait`, sans fil ni attente, à une
  échéance de réveil que la boucle de l'éditeur pose tant que la demande est en cours, toutes les
  `editor.language.open_check_ms` (sinon la boucle ne se réveille qu'à la demande, D16), jusqu'à la fin d'`open`, au
  plus `editor.language.open_wait_ms` ; passé ce délai, la réponse est `refused` avec la raison « pas de réponse »,
  l'échéance est retirée, et la fin d'`open` est encore relevée à la première passe qui vient d'elle-même) ; elle ne sait que ce que le système lui dit : **la demande acceptée
  ou refusée** (le code de sortie de `open`), jamais quel volet s'est ouvert (M7). Quand les deux langues sont les
  mêmes, ni phrase ni bouton. **Le programme nu** (lancé par `cargo run` ou `target/release/…`, comme le fait le
  mainteneur) n'entre pas dans la liste « Applications » (17.4) : la phrase ne l'y envoie pas et n'a **pas de
  bouton** ; elle dit, selon la réponse du mainteneur à la question 23 (« Une phrase, sans bouton », option 1) :
  « Lancé sans paquet, l'éditeur
  prend pour les menus et fenêtres du Mac la première de vos langues qu'il connaît (« Français »). Pour leur donner
  une autre langue, ouvrez-le par son paquet (`--app-bundle`). » ; le programme nu se reconnaît sans rien lire de
  plus : son paquet principal n'a pas d'identifiant (`NSBundle::mainBundle().bundleIdentifier()`, la lecture de la
  garde de 14.10).
- **Windows** (servi par `system_ui`, 17.14 D1 ; l'éditeur ne tourne aujourd'hui que sous macOS) : à l'ouverture, avant toute fenêtre, puis **à chaque changement**, l'hôte pose les langues du
  processus (FW17, `SetProcessPreferredUILanguages`, LS9) : la langue de l'éditeur, dans la forme que donne la règle
  des variantes (ci-dessous), puis les quatre premières de la personne (le système n'en prend que cinq, LS9) ;
  **chaque boîte, menu de fenêtre et alerte ouverts ensuite** la prennent, si les ressources de cette langue sont
  installées sur la machine ; une boîte déjà ouverte garde les siennes ; une langue absente de la machine est dite
  (`absent`, 17.8). **Avec `editor.language` au « système », la même règle** : la langue que parlent nos mots (17.5 :
  la première de la personne qui est dans la table, sinon le repli), puis les quatre premières de la personne ; une
  seule règle pour une même valeur, à l'ouverture comme après un retour au « système » (17.14, D1 (7)) ; seul
  `editor.language.system_texts = system` vide la liste (LS9).
- **Linux** (servi par `system_ui`, 17.14 D1) : **seul un programme que notre code lance suit** : il reçoit `LANGUAGE=<forme gettext>` (la règle des variantes, ci-dessous) dans **son**
  environnement (`Command::env`, sûr : l'environnement de notre processus n'est jamais modifié, ce que Rust 2024
  marque `unsafe`) ; c'est le cas de `zenity` quand `fenetre-boites-fichiers` le lance lui-même pour une boîte de
  fichiers sans portail (14.6) `[à vérifier au départ de ce lot : s'il passe par rfd, il rejoint le cas suivant]`.
  **Ce que `rfd` lance garde la langue de la session** : `rfd` lance `zenity` lui-même, sans moyen de lui donner un
  environnement (LS12), pour l'alerte quand `system_ui.alert.linux = zenity` (14.6) et pour ses boîtes ; l'état le
  dit (`session`, avec la raison « lancé par rfd »). Si la langue des messages de la session est `C` ou
  `POSIX`, gettext ignore `LANGUAGE` (LS20) : au défaut, nos mots sont aussi la langue de repli (17.5), rien ne se
  sépare ; si la personne a choisi une langue dans l'éditeur, le programme lancé reste dans la langue de repli et
  l'état le dit (`session`, raison « session en C : le programme lancé ignore LANGUAGE »), jamais `follows` (17.14, D1 (7)). Le portail, le gestionnaire de
  fenêtres et le service de notifications parlent la langue de la session : dit (17.3 (3)).

**La règle des variantes, sous Windows et Linux** (M2 de la troisième conformité ; elle tient la réponse à la
question 21 sur toutes les plateformes ; l'éditeur, qui ne tourne que sous macOS, ne l'appelle pas : elle s'écrit une
fois, dans le service de `system_ui`, avec ses cas, 17.14 D1 (5) et (7)) :
pour la langue de l'éditeur, **la variante de la personne** si sa liste porte une entrée de cette langue (reconnue
à sa langue seule : `zh-TW`, `zh_HK.UTF-8`), donnée telle quelle, dans la forme que son système lui a déjà donnée
(sous Linux sans son codage : `zh_HK`) ; sinon **le premier identifiant de la table** pour cette langue, dans la
forme de ce système, **lue dans la table de l'hôte** (qui porte les formes de Windows et de gettext, 17.3 (4), D2
(1)), jamais écrite dans le code. Ce que Windows accepte pour le chinois traditionnel (`zh-TW` ou `zh-Hant`) est
`[à vérifier au lot win32-pont-langue]` (essai 7) ; la table d'un hôte porte `zh-TW` d'ici là. Sous macOS, le Mac fait ce choix lui-même (LS22).

`editor.language.system_texts` à `system` laisse les textes du système au choix du système sous Windows et Linux
aussi (aucune langue posée, aucune variable donnée) ; sous macOS il ne change rien, le Mac décidant toujours, et son
écriture le dit (17.8, REG-14) ; l'état le dit aussi.

**17.7 Ce que voit la personne.** Sous macOS réglé en français : le menu du bouton vert, ses entrées en plein écran,
les boîtes de fichiers et les entrées qu'AppKit ajoute sont en français, comme dans le Finder, dans le paquet comme
dans le programme nu. Si elle choisit l'allemand dans l'éditeur : tout ce qui est à nous passe en allemand aussitôt ;
les menus et fenêtres du système restent en français ; sous la ligne de la langue, une phrase le dit, dans la langue
de l'éditeur, avec les deux langues nommées chacune dans sa propre langue, par la table (17.3 (4)) : « Les menus et
fenêtres du Mac restent en « Français », la langue que le Mac donne à Trillion3D. Pour les mettre en « Deutsch » :
Réglages Système › Général › Langue et région › Applications, puis rouvrir l'éditeur. » (une seule étiquette de
`labels.rs`, en quinze langues), et un bouton « Ouvrir Réglages Système ». Dans le programme nu, la phrase de 17.6
(question 23), sans bouton. Si elle donne l'allemand à l'éditeur dans
Réglages Système, au lancement suivant tout est en allemand, nos mots compris tant que `editor.language` reste au
« système » (17.5). Sous Windows : la boîte ouverte après le changement est en allemand si Windows a la langue
allemande installée, sinon la ligne le dit. Sous Linux : la boîte du portail, et ce que lance `rfd`, restent dans la
langue de la session, et la ligne le dit. La phrase et le bouton sont **la note de la ligne de la langue**, une
pièce du composant de la ligne de réglage qui lui manque aujourd'hui : elle est demandée à `editeur-reglages.md` et
à l'agent des composants (17.14 ; DEC-265, REG-9) ; la fenêtre ne la dessine jamais elle-même, et le lot l'attend
(17.10).

**17.8 Tout pilotable, tout réglable** (règles 3 et 4). **Les commandes** se déclarent dans le module de commandes de
l'éditeur (`src/command.rs`, module `preview`) sous son préfixe du moment : `preview.` aujourd'hui, `editor.` quand
`editeur.md` renomme toutes les siennes (son pas 2), puis ceux du service de `system_ui` (17.14, D1 (2)) ; **un nom à la fois, jamais deux** : D1 (6) dit comment
l'éditeur passe au service.
**Les réglages** sont aujourd'hui des lignes d'exemple de la fenêtre Réglages, sous `general.` comme la langue
elle-même (`general.language`, `sample_data.rs` l. 238, écrite par `preview.setting.set`) :
`general.language_system_texts`, `general.language_settings_address`, `general.language_open_check_ms`,
`general.language_open_wait_ms` ; ils prennent les noms `editor.language.*` du tableau ci-dessous quand
`editeur.md` déclare `editor.language` (avec elle), puis ceux du service (D1 (2)), au même passage que les commandes.

| Commande ou événement | Arguments | Rend | Classe |
|----------|-----------|------|--------|
| `preview.language.status` | — | la langue de l'éditeur, celle que le système a choisie pour l'application à l'ouverture, celle que parlent ses textes maintenant ; par sorte de surface de 17.2 : `follows` (la langue de l'éditeur), `system_choice` (macOS : la langue que le Mac donne à l'éditeur, autre que la sienne, 17.6), `session` (un autre processus, ou un programme lancé par `rfd`), `absent` (langue non installée ou non prise), et sa raison ; la réponse de la dernière demande d'ouverture de Réglages Système (`accepted`, `refused`, `pending`) | `observe` |
| `preview.language.open_system_settings` | — | lance la demande (17.6 ; l'éditeur ne compile que sous macOS) et rend `pending` ; la réponse vient par l'état et par l'événement ; sans session graphique, ce que dit `open` (`[à vérifier au lot]` : depuis un terminal à distance, `open` peut ouvrir Réglages Système sur la session de la personne connectée ; la commande rend alors « acceptée », ce qui est vrai) (PIL-5) ; sous Windows et Linux, la commande n'existe que dans le service de D1 (17.14, D1 (2) et (7)) | `control` (n'écrit rien ; ouvre une fenêtre d'une autre application) |
| événement `preview.language.changed` (PIL-12) | — | émis quand la langue de l'éditeur change, et quand la réponse d'une demande d'ouverture arrive : le contenu de `preview.language.status` | — |

`preview.language.status` et l'événement marchent sans fenêtre (PIL-5). *[Note d'un amendement validé par l'agent qui conduit le 2026-12-13 (DEC-233), le texte validé ci-dessus inchangé : `reglages.md` amendement 60, point 6 bis — la table ci-dessus gagne une ligne : `<préfixe du moment>.language.note` (aujourd'hui `editor.language.note`), sans argument, rend la note de la ligne de la langue (`SettingNote` : clé, anglais source, arguments nommés, et le bouton), classe `observe`, relue sur l'événement de la langue ; son essai `the_language_note_is_the_answer_of_its_note_command` ; ligne du lot `editeur-langues-systeme` de 17.10.]* Le changement de langue lui-même est
aujourd'hui `preview.setting.set` sur `general.language`, puis `setting.set editor.language` quand `editeur.md` la
déclare. **Réglages** (portée utilisateur ou poste, sources de `editeur.md` §9 :
Global, joueur, séance ; aucune valeur par niveau de rendu ; leurs noms d'exemple d'aujourd'hui sont dits plus haut) :

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|---------------|----------------------------|
| `editor.language.system_texts` | choix : `editor`, `system` | `editor` : la demande du mainteneur du 2026-12-03 (« attention au multi langue ») | les deux valeurs | — | utilisateur | Windows : à la prochaine boîte ; Linux : au prochain programme lancé ; **macOS : sans effet, le Mac décide (question 20)** : son écriture répond « sans effet sous macOS » avec la raison (REG-14), comme celles que `editeur.md` §9 marque « sans effet » | — |
| `editor.language.system_settings_address` | texte | `x-apple.systempreferences:com.apple.Localization-Settings.extension` (LS19) : une adresse qu'Apple ne documente pas, donc changeable sans reconstruire si un macOS la change | une adresse qui commence par `x-apple.systempreferences:`, rien d'autre : aucun `-` en tête, aucun autre schéma, aucun chemin (`open` ouvre aussi un fichier ou lance une application, et un texte qui commence par `-` serait lu comme une de ses options) ; une valeur hors de cette plage est refusée avec le message qui la dit (REG-6, PIL-9) | — | poste | au prochain clic | — |
| `editor.language.open_check_ms` | entier | 100 ; **à mesurer au lot** (le temps de réponse d'`open`, relevé au compte rendu, REG-3) ; raison : la réponse vient avant qu'on la remarque attendre, et la boucle ne se réveille que pendant une demande en cours, au plus dix fois par seconde | 10 à 1 000 | ms | poste | immédiat | — |
| `editor.language.open_wait_ms` | entier | 10 000 ; **à mesurer au lot** (même relevé, REG-3) ; raison : `open` rend la main en moins d'une seconde quand il le peut ; au-delà, la demande est tenue pour perdue, et dite | 1 000 à 60 000 | ms | poste | à la prochaine demande | — |

La phrase et le bouton de 17.7 ne sont pas des réglages : ils se montrent quand les deux langues diffèrent, et
seulement alors. Rien d'autre n'est une valeur : les identifiants et les noms viennent de la table, la langue de
développement de `FALLBACK`.

**17.9 La frontière de Windows : FW17, et son dossier `unsafe`** (DEC-083, DEC-086 ; à porter à l'annexe du §10 à la
validation). **La lecture des langues de la personne ne passe pas par la frontière** : `sys-locale` 0.3.2 la fait par
une fonction sûre, `get_locales` (LS10), MIT OR Apache-2.0 (deux licences de la liste blanche de `deny.toml`,
l. 24 et 25), 15 072 octets, **aucune dépendance sous Windows** (ses propres déclarations ; `libc` sous Android, des
crates du web en option) ; elle n'est prise que pour la cible Windows, par le module qui lit la langue du système dans le moteur (17.14, D2
(6)) ; son téléchargement est autorisé par le mainteneur (DEC-276 (4) ; sa réponse du 2026-12-03, sous la
question 21) et se fait au lot qui la prend. **FW17 ne garde que ce qu'aucune crate sûre ne fait** : `t3dd_win32_bridge`,
`src/shell/language.rs` : `set_process_languages(ids: &[&str]) -> Result<u32, LanguageRefused>` (rend le nombre de
langues que le système a prises, 0 si aucune), `clear_process_languages()`, `process_languages(out: &mut Vec<String>)`
(la relecture qui vérifie la pose) ; appels `SetProcessPreferredUILanguages`, `GetProcessPreferredUILanguages` ;
option `Win32_Globalization` de la crate `windows` déjà prise (MIT OR Apache-2.0) ; marques PW de l'annexe : la
liste à double fin nul faite et bornée côté sûr, la taille lue avant l'appel qui écrit. **Recherche faite le
2026-12-03** (LS10, ses adresses) : `winsafe` n'offre ni la pose ni la lecture ; `windows` et `windows-sys` les
marquent `unsafe` ; `sys-locale` ne lit que les langues de la personne ; `tauri-kit-locale` (250 téléchargements)
ne fait, d'après sa description, qu'une lecture ; crates.io ne rend rien pour « SetProcessPreferredUILanguages » ;
la seule autre voie, la langue d'un fil (`SetThreadPreferredUILanguages`), est `unsafe` de même et devrait être
posée sur chaque fil qui ouvre une boîte. **Aucun `unsafe` neuf sous macOS ni sous Linux.** Conçue sans être
mesurée (DEC-148, DEC-142) : essayée par la CI de Windows à la porte (14.12, la règle de fusion).

**17.10 Les lots.** **Cet amendement n'a que deux lots** : celui de l'éditeur et celui de la frontière de Windows.
Tout ce qui sert la langue dans le moteur (la lecture pour tout hôte, la table d'un hôte, le service de `system_ui`,
le passage de l'éditeur à ce service, la table d'un jeu) est demandé à ses propriétaires, avec ce que chacun doit
tenir (17.14, D1 à D4) ; leurs lots s'écrivent chez eux (voie choisie à la cinquième conformité, 17.13 (16)) ; de
même la note d'une ligne de réglage, demandée à `editeur-reglages.md` et à l'agent des composants (17.14). Une
ligne de rangement ou de manifeste suit la règle de partage du §14 (« Règle de partage des fichiers »). Le lot de
l'éditeur passe dans la file unique d'`editeur.md` §14.2, un lot à la fois ; ses chemins sont ceux d'aujourd'hui
(`examples/p2-apercu/`), les mêmes sous `crates/t3dd_editor/` s'il part après E2 d'`editeur.md`.

| Lot | Contenu | Fichiers possédés | Attend | Critère de fin | Essais nommés |
|-----|---------|-------------------|--------|----------------|---------------|
| `editeur-langues-systeme` | macOS, l'éditeur : 17.3 (2) et (4), 17.4, 17.5 (l'éditeur lit lui-même la langue du système), 17.6 (macOS : le Mac décide ; la phrase propre au programme nu, réponse à la question 23), 17.7, les deux commandes, l'événement, les quatre lignes d'exemple | dans l'éditeur : `build.rs` (neuf : il lit `src/languages.rs` et `src/app_facts.rs` par `#[path]`, sans aucune dépendance de construction ; il décide lui-même de l'argument de l'éditeur de liens, 17.4), `tests/system_texts_language.rs` (neuf : le lanceur des essais 3 et 4 (a)), `src/languages.rs` (neuf, des données seulement : la table des quinze langues en n-uplets, leurs codes, leurs identifiants d'Apple, un ou plusieurs, leurs noms dans leur propre langue ; la langue de repli ; sans dépendance), `src/app_facts.rs` (neuf : la seule fonction de la liste de propriétés, pure, appelée par `bundle.rs` et par `build.rs`, les identifiants et le repli en arguments ; essai 1), leurs deux lignes `mod` dans `src/main.rs`, sous `#[cfg(target_os = "macos")]` comme les autres (règle de partage), `src/labels.rs` (la table prise de `languages.rs` ; la lecture de 17.5 et le regard de l'identifiant dans la table, ou l'appel de ceux de D2 s'ils sont fusionnés avant (17.5) ; les étiquettes des deux phrases ; essais 6 et 9, l'essai 9 seulement si la lecture est écrite ici), `src/bundle.rs` (essai 2), `src/args.rs` (`--print-languages` ; `-AppleLanguages` et sa valeur acceptés et laissés au système), `src/command.rs` (les deux commandes, l'événement ; essai 11), `src/asks.rs` (la seule fonction des boutons d'alerte ; essai 5 (b)), `src/sysmenu.rs` (essai 5 (a)), `src/sample_data.rs` (la liste des langues prise de la table ; l'aide de `general.language` ; les quatre lignes d'exemple), `src/app.rs` (le choix de la phrase et du bouton, donnés à la note de la ligne de la langue, que dessine le composant demandé en 17.14 ; la demande en cours, son échéance de réveil et sa fin), `src/selftest.rs` (essai 4 (b)), `Cargo.toml` (options `NSBundle` et `NSArray` de `objc2-foundation` ; la clé `build-script` ; la dépendance à la crate de D2, si D2 en crée une et qu'elle est fusionnée avant, 17.5) | la validation de cet amendement ; sa place dans la file unique d'`editeur.md` ; **la note d'une ligne de réglage, fusionnée** (la demande à `editeur-reglages.md`, 17.14, livrée par l'agent des composants) *[Note d'un amendement validé par l'agent qui conduit le 2026-12-13 (DEC-233), le texte validé ci-dessus inchangé : `reglages.md` amendement 60, point 6 bis — décision de l'agent qui conduit (DEC-090) : la note de la ligne de `editor.language` vient d'**une troisième commande de ce lot, `<préfixe du moment>.language.note`, aujourd'hui `editor.language.note`** (`observe`, sans argument, elle rend un `SettingNote` de `t3dd_settings` : la phrase et les mots du bouton en `NoteText`, une clé, le texte anglais source et ses arguments nommés, que la fenêtre traduit par `labels.rs` ; chaque clé une constante de `labels.rs` que `command.rs` lit ; les appels du bouton, par exemple `<préfixe du moment>.language.open_system_settings`), déclarée par `note(status = …, topic = …)` sur `editor.language`, relue sur `<préfixe du moment>.language.changed` ; les trois noms suivent ensemble la règle « un nom à la fois » de 17.8 ; **`<préfixe du moment>.language.status` garde sa forme, rien n'est retiré**. Elle s'ajoute à la surface de ce lot et à ses fichiers (`src/command.rs` : la commande ; `src/settings.rs` : l'attribut `note` ; `src/labels.rs` : les clés et leurs textes), avec son essai `the_language_note_is_the_answer_of_its_note_command` (dans `src/command.rs`, son module d'essais : la commande rend la clé, l'anglais source et les arguments que la ligne montre, pour chaque état de 17.7 ; faute : une phrase sans clé, ou la note tirée de `<préfixe du moment>.language.status`), **qui entre au critère de fin de ce lot** (vert sur la machine de mesure, vu rouge sur sa faute). Fusionnés d'abord aussi : **`editeur-lien`** (le pas 3 d'`editeur.md`, qui passe les ensembles de commandes de l'éditeur à l'hôte par `ProgramCommands::sets`, demande C d'`editeur-reglages.md`), `reglages-note-au-schema` et L3b `reglages-note-declaree` ; sans eux, l'éditeur refuserait de démarrer (`setting.note_invalid`).]* | les essais 1, 2, 3, 4, 5 (a) et (b), 6, 9 (seulement si la lecture est écrite dans l'éditeur, 17.5) et 11 verts sur la machine de mesure, chacun vu rouge sur sa faute ; C-1 mesuré avec le script de construction (le temps du build incrémental de l'éditeur, une ligne changée dans une crate feuille), versé au compte rendu ; le temps de réponse d'`open` relevé (17.8) ; `cargo check -vv` de l'éditeur pour une cible Linux, sans avertissement, la sortie du script ne portant aucun argument de l'éditeur de liens (règle de 14.12 ; faute vue rouge : l'argument passé pour Linux) ; les passes à la main de 17.15 ; `tools/check.sh` | 1, 2, 3, 4, 5 (a), 5 (b), 6, 9 (seulement si la lecture est écrite dans l'éditeur, 17.5), 11 |
| `win32-pont-langue` | FW17 et ses marques PW | `crates/t3dd_win32_bridge/src/shell/language.rs` (neuf, avec l'essai 7) ; une ligne `mod language;` dans `crates/t3dd_win32_bridge/src/shell/mod.rs` et l'option `Win32_Globalization` dans la liste des options de `windows` de `crates/t3dd_win32_bridge/Cargo.toml` (règle de partage du §14 : une ligne de rangement, une ligne d'option ajoutée par le premier lot qui l'emploie) | `win32-pont-L1` ; la validation du amendement [`014-les-surfaces-du-systeme-dec-275`](014-les-surfaces-du-systeme-dec-275.md), et D1 reprise par cette validation (17.14 ; sans le service de D1, FW17 n'aurait aucun appelant) ; l'inscription de la crate par l'agent qui conduit (DEC-086) | audit de chaque appel ; compilé sur le Mac pour les deux cibles Windows ; essais à la porte | 7 |

**Ce qu'aucun de ces lots ne touche** : les fichiers de `fenetre-boites-fichiers` (14.12, non parti), qui donne
l'environnement de `zenity` selon D1 (1) dans ses propres fichiers, s'il lance `zenity` lui-même.

**17.11 Les essais**, chacun vu rouge sur sa faute posée avant d'être vu vert, la faute consignée au compte rendu.
(1) `app_facts_declare_each_language_once` (`src/app_facts.rs` de l'éditeur, macOS) : la liste porte les
identifiants donnés (ceux de la table), dans leur ordre, chacun une fois, et la langue de repli comme langue de développement ;
avec les clés du paquet, elles aussi ; sans clé donnée (le programme nu), **seulement les deux clés de langue, sans
identifiant** (fautes : une langue sautée ; une langue en double ; un des deux identifiants du portugais ou du
chinois perdu ; la langue de développement écrite à part ; un identifiant dans le programme nu). L'argument de
l'éditeur de liens, décidé par `build.rs`, est vu par le critère de fin du lot (17.10). (2) `the_bundle_names_the_program_by_its_one_name_and_holds_it`
(l'essai existant de `bundle.rs`) gagne : la liste du paquet porte les dix-sept identifiants de la table et la langue
de repli (**rouge aujourd'hui** ; faute : la liste du programme nu écrite dans le paquet, sans identifiant).
(3) `the_system_texts_speak_the_language_of_the_editor` (**`tests/system_texts_language.rs`, macOS seulement, sans
fenêtre, dans `cargo test`** : il lance le programme construit, une fois par cas, `CARGO_BIN_EXE_…`, avec `--print-languages`,
qui écrit sur une ligne la langue de nos mots, la première langue choisie pour l'application et celle qu'AppKit
choisit pour lui-même (`NSBundle::bundleWithIdentifier("com.apple.AppKit")`, ses `preferredLocalizations`), puis sort
avant toute fenêtre ; la langue n'étant lue qu'une fois par processus, chaque cas est un processus), sans `--language` et sans langue choisie dans l'éditeur (le défaut, « la
langue du système ») ; `-AppleLanguages` y tient lieu de la liste de la personne, celle que Réglages Système
donnerait, sans rien changer à la machine (LS7) ; **jugé : la langue de nos mots est l'entrée de la table de
l'identifiant choisi pour l'application, et AppKit a la variante de cet identifiant** ; l'essai reste juste avec la
réponse à la question 20 (nos mots, au défaut, viennent de `preferredLocalizations` de l'application, 17.5, le même
calcul que celui d'AppKit) et tient celle de la question 21. Les cas, et ce qu'ils attendent (mesurés, LS22) :
`fr` → `fr`, AppKit `fr` ; `en`, `de`, `id`, `it`, `ja`, `ko`, `ru`, `tr`, `vi`, `ar`, `hi` → eux-mêmes ; `pt-BR` → `pt`, AppKit `pt_BR` ; `pt-PT` → `pt-PT`
(nos mots portugais), AppKit `pt_PT` ; `zh-Hans-CN` → `zh-Hans`, AppKit `zh_CN` ; `zh-Hant-TW` → `zh-Hant` (nos mots
chinois), AppKit `zh_TW` ; `zh-Hant-HK` → `zh-Hant`, AppKit `zh_TW` ; la liste (`zh-Hant-TW`, `ja`) → `zh-Hant`,
AppKit `zh_TW` ; `es-419` → `es` ; `fr-CA` → `fr` ; `nl` (hors de la table) → `en`, AppKit `en` ; la langue prise
pour chaque cas est écrite au compte rendu (**rouge aujourd'hui** : AppKit choisit `en` pour `fr`) ; un cas qui ne
donne pas ce qu'il attend arrête le lot, qui revient à l'architecte (fautes : la liste retirée du programme nu ; la
langue de nos mots lue dans `LANG` ; l'argument de l'éditeur de liens non passé ; `zh-Hant` retiré de la table, qui
fait tomber le chinois traditionnel sur l'anglais). (4) `a_different_language_is_said_and_leads_to_the_system_settings`,
en deux parts. (a) Dans le même fichier, sans fenêtre : `--print-languages --language de -AppleLanguages (fr)` : nos
mots en allemand, AppKit en `fr`, l'état `system_choice` et la phrase (en allemand) écrits ;
`--language fr -AppleLanguages (fr)` : aucun écart, aucune phrase (fautes : l'écart non dit ; l'écart dit quand les
langues sont les mêmes ; le nom d'une langue pris ailleurs que dans la table). (b) Dans l'auto-essai de l'éditeur
(`--self-test`, en fenêtres montrées, une passe à la fin du travail ; les pas qui posent déjà `general.language`,
`selftest.rs` l. 976 à 984) : une langue autre que celle de la machine posée ; l'auto-essai joue les deux cas de
17.6, le paquet étant imité par un double de la lecture de l'identifiant du paquet principal (le seul fait qui les
sépare) : programme nu, la phrase de la question 23, sans bouton ; paquet, la phrase de 17.7 et le bouton ; le bouton appelle `preview.language.open_system_settings`, dont le lancement passe, dans l'auto-essai, par
un double qui note le programme et l'adresse demandés au lieu de les lancer ; l'état passe à `pending` puis à la
réponse du double ; le processus ne s'est pas rouvert (son numéro inchangé) ; la langue revenue au « système » :
ni phrase ni bouton (fautes : la phrase absente quand les langues diffèrent ; la phrase montrée quand elles sont les
mêmes ; une réouverture ; l'adresse écrite en dur au lieu du réglage ; le bouton montré dans le programme nu). (5) (a) `no_predefined_row_without_our_words`
(`src/sysmenu.rs`, unitaire) : la barre bâtie dans chacune des quinze langues n'a aucune rangée prédéfinie sans nos
mots, hors séparateur (faute : une rangée prédéfinie sans texte) ; (b) `alert_buttons_are_always_ours`
(`src/asks.rs`, unitaire) : la fonction des boutons d'alerte ne rend que des boutons à nos mots (faute : une alerte
`MessageButtons::OkCancel`). (6) `the_system_language_is_read_without_a_program` (`src/labels.rs`) :
l'ouverture ne lance aucun programme pour lire la langue (faute : le retour de `defaults`). (7)
`process_languages_follow_the_editor` (`crates/t3dd_win32_bridge/src/shell/language.rs`, FW17, à la porte) : après la pose de `de-DE`, la relecture rend `de-DE` en
tête ; la pose de `zh-TW` relue `zh-TW` (ce que Windows accepte, 17.6) ; avec six langues données, la pose est
refusée ; après le retour au système, la liste est vide (fautes : la liste finie par une
seule fin nulle ; `clear` qui pose une liste vide au lieu du tampon nul ; six langues passées au système). (9) `the_chosen_identifier_finds_its_language` (`src/labels.rs` de l'éditeur, macOS
seulement, comme le regard qu'il essaie) : les identifiants choisis `pt` et `pt-PT` → portugais, `zh-Hans` et
`zh-Hant` → chinois, `es` → espagnol, un identifiant hors de la table (`nl`) → repli (fautes : `pt-PT` ou
`zh-Hant` non rapportés à leur langue ; un identifiant hors de la table qui tombe ailleurs que sur le repli). Les
cas de Windows et de Linux (la langue seule, la région et le codage retirés, l'ordre de gettext) sont à D2 (5), ceux
de la règle des variantes à D1 (7) : l'éditeur n'appelle ni ces lectures ni cette règle. (11) `open_system_settings_opens_the_address_of_the_setting` (`src/command.rs`, unitaire, macOS
comme tout l'éditeur) : la commande préparée est `/usr/bin/open` avec l'adresse lue dans le réglage ; une adresse
hors de `x-apple.systempreferences:`, ou qui commence par `-`, est refusée à l'écriture avec la plage admise ;
l'écriture du réglage des textes du système répond « sans effet » ; une demande en cours pose une échéance de
réveil, retirée à la fin d'`open` ou au délai (fautes : l'adresse écrite en dur ; `-a Terminal` ou `file:///`
acceptés ; une écriture sans effet acceptée en silence ; aucune échéance pendant `pending`). La réponse hors de
macOS (`absent` et sa raison) n'est pas dans l'éditeur : elle est au service de D1, avec son essai (D1 (7)). (8), (10), (12) à (15) : passés aux demandes de 17.14, avec leurs cas et leurs fautes (D1 (7), D2 (5)).

**17.12 Les seize défauts, et ce que l'amendement fait mieux.**

| # | Évité ? | Comment | Vérification |
|---|---------|---------|--------------|
| D1 | sans objet | aucune donnée de jeu ni objet partagé : la langue est un réglage et un fait | — |
| D2 | sans objet | rien sur le chemin d'une image ; la lecture est faite une fois, à l'ouverture, par l'éditeur (dans le moteur, 17.14 D2) | — |
| D3 | sans objet | rien de la simulation ni du rendu | — |
| D4 | oui | rien dans une image : tout se fait à l'ouverture, au changement de langue et au clic | aucun appel dans le chemin d'une image (relecture) |
| D5 | sans objet | aucune réflexion ; commandes et réglages déclarés comme les autres | — |
| D6 | sans objet | aucun shader | — |
| D7 | sans objet | aucun rendu | — |
| D8 | sans objet | aucune synchronisation de la carte | — |
| D9 | sans objet | aucun script | — |
| D10 | oui | changer de langue ne demande jamais de reconstruire : nos mots changent aussitôt ; le script de construction ne se relance que pour `build.rs`, `languages.rs` et `app_facts.rs` | C-1 mesuré au lot |
| D11 | sans objet | le mode Play n'est pas touché ; un jeu lancé par l'éditeur lit sa propre langue (17.14) | — |
| D12 | sans objet | aucun monde ni réseau | — |
| D13 | oui | l'ouverture n'attend plus un programme pour lire la langue (17.1 (1)) ; le clic n'attend pas `open` | essais 6 et 4 (b) |
| D14 | oui, à mesurer | un script de construction relancé seulement quand `build.rs`, `languages.rs` ou `app_facts.rs` change ; il lit ces deux fichiers de l'éditeur par `#[path]`, sans aucune dépendance de construction ; aucune crate neuve | C-1 mesuré au lot `editeur-langues-systeme` (17.10) |
| D15 | oui | aucune latence ajoutée à une image ; à l'ouverture, une lecture (`preferredLocalizations`) et rien d'autre : aucune réouverture | essai 4, essai 6 |
| D16 | oui | la langue est lue une fois et l'état calculé au changement seulement | relecture ; essai 4 |

**Mieux que l'éditeur étudié, et mesurable** : il ne déclare au système que l'anglais (LS15) ; sur un Mac en
français, ses menus du système et ses boîtes sont donc en anglais, comme les nôtres aujourd'hui (**déduit** de sa
liste de propriétés et de LS4, non regardé à l'écran) ; ses propres mots changent à chaud. Ici : les textes du
système suivent la langue de l'éditeur dans chacune des quinze langues (essai 3), d'accord avec nos mots tant que la
personne n'a choisi aucune langue dans l'éditeur ; sous macOS, si elle en choisit une autre que celle que le Mac donne
à l'éditeur, l'écart est dit et un bouton mène là où le Mac la règle (essai 4) ; sous Windows, un changement atteint
la boîte suivante. **C-10, C-11** : sans objet (aucun coût dans une image ; rien de l'image). **Le coût** : une
lecture à l'ouverture au lieu d'un programme lancé (17.1 (1)) ; rien de plus, aucune réouverture. **État de l'art**
(LS13 à LS16, LS21) : Chrome sous macOS suit seulement la langue du système et déclare ses langues (55 `.lproj`) ;
Godot, Blender, les éditeurs de JetBrains ne déclarent que l'anglais (ce qu'ils montrent est déduit de leur liste,
non regardé) ; Godot demande une relance pour sa langue ; Electron est borné à ses `.lproj` ; sous Android 13 et
suivants, le système offre à une application de poser sa propre langue, synchronisée avec ses réglages (LS21).
**Aucune des applications de bureau lues ici** ne fait suivre au système une langue choisie dans l'application.
**Notions tirées de Trillion3D** : l'éditeur web déclare la langue de sa page au navigateur (`src/runtime/player.ts`
l. 68, `src/features/export/page.ts` l. 14) : c'est la même idée, dire au système qui dessine ses propres textes
quelle langue parler. **Export web** : sans objet ici (le navigateur dessine ses textes dans sa langue ; la page
déclare la sienne, comme le web le fait déjà).

**17.13 Alternatives rejetées.** (1) **`CFBundleAllowMixedLocalizations`** (LS3) : AppKit suivrait la liste de la
personne sans regarder la nôtre : une seizième langue (le néerlandais) chez AppKit à côté de nos mots de repli en
anglais, deux langues à l'écran. (2) **Des dossiers `.lproj`** vides : seulement dans le paquet, jamais dans le
programme nu ; une seconde liste, en dossiers ; LS1 est la clé faite pour des mots tenus dans le code. (3) **Un
`#[unsafe(link_section = "__TEXT,__info_plist")]`** (la voie d'`embed_plist`) : un `unsafe` hors d'une
crate-frontière, quand l'argument de l'éditeur de liens fait la même chose sans (DEC-083). (4) **Toujours lancer par
le paquet** (un lanceur de Cargo qui fait un `.app` à chaque `cargo run`) : une copie à chaque essai, et le programme
nu reste faux pour qui le lance tel quel. (5) **Poser `AppleLanguages` dans les préférences de notre processus au
démarrage** : la liste est lue une fois et gardée (LS4), et l'ordre du premier usage n'est pas à nous (winit,
AppKit) ; la clé n'est en outre pas une interface (LS6, un indice). (6) **Dessiner nous-mêmes le menu du bouton vert
et les boîtes** pour en choisir la langue : contraire à DEC-275 (une surface du système reste celle du système).
(7) **Sous Linux, `zenity` à la place du portail quand les langues diffèrent** : la boîte du bureau (celle de KDE sous
KDE) est perdue, `zenity` manque dans un bac à sable, pour un écart que la langue de la session ferme ; l'écart est
dit. (8) **Garder `LANG` et `AppleLocale` sous macOS** : la région n'est pas la langue, et un terminal pose `LANG` à
sa guise : nos mots et ceux d'AppKit se sépareraient (17.1 (1)). (9) **Sous macOS, l'éditeur qui se rouvre seul une
fois à l'ouverture avec `-AppleLanguages`** (option 1 de la question 20, que l'architecte recommandait) : écartée par
la réponse du mainteneur (« Laisser le Mac décider ») ; avec elle partent `editor.relaunch`,
`editor.language.restart_at_opening`, la réouverture dans `src/main.rs` et son essai. (10) **Écrire la langue choisie
dans les réglages du système propres à l'éditeur** (option 2) : écartée par la même réponse ; deux endroits
garderaient la même langue (et la clé n'est pas une interface, LS6). (11) **Ouvrir Réglages Système par
`NSWorkspace::openURL`** (sûre) : son option `NSWorkspace` serait neuve dans le graphe et allume treize options
d'`objc2-foundation` et `bitflags` dans toutes les crates qui prennent `objc2-app-kit` 0.3.2, `t3dd_metal_bridge`
comprise (les options s'unifient), pour un clic rare ; `/usr/bin/open` rend la même réponse (acceptée ou refusée) sans
rien ajouter (LS19). (12) **Prendre `sys-locale` aussi sous macOS et Linux** : sous macOS elle lit la liste de la
personne, pas le choix du système pour notre application (17.5) ; sous Linux elle ne suit pas la règle de `C` de
gettext (LS20) ; la lecture de D2 (1) suffit. (13) **Déclarer seulement `pt-BR` et `zh-Hans`** (option 2 de la
question 21) : écartée par la réponse du mainteneur (« La variante proche ») : une personne en portugais du Portugal
ou en chinois traditionnel aurait perdu une langue qu'elle lit. (14) **Traduire deux langues de plus** (portugais du
Portugal, chinois traditionnel ; option 3) : écartée pour maintenant ; elle reste possible plus tard, par deux
colonnes de la table et leurs identifiants, sans rien changer d'autre. (15) **Déclarer `pt` et `zh` seuls** (le
premier texte de 17.4) : mesuré (LS22), le chinois traditionnel tombait sur l'anglais et le portugais du Portugal
avait AppKit en portugais du Brésil : la réponse à la question 21 n'était pas tenue. (16) **Écrire ici la lecture et le service du moteur** (le texte des troisième et quatrième reprises : une
table offerte par l'hôte, trois faits `platform.language.*`, une vue offerte à `system_ui`, une crate partagée) :
chaque reprise y ajoutait un mécanisme d'un autre design (les offres de `core.md`, les faits de `reglages.md`, la
surface de `system_ui` du amendement [`014-les-surfaces-du-systeme-dec-275`](014-les-surfaces-du-systeme-dec-275.md), le paquet d'un jeu d'`application-native.md`) et ses écarts (une crate
en couche 0 hors du socle, des faits sans ligne dans `KNOWN_FACTS` ni type de liste dans `FactValue`, une vue sans
emprunt possible dans une offre, un repli à deux places, un lot de lecture qui attendait l'éditeur). **La voie
choisie** : cet amendement ne tient que ce qu'il possède (l'éditeur, la frontière FW17, les règles 17.3 à 17.7) et
pose le reste en quatre demandes précises (17.14, D1 à D4), chacune à son propriétaire, avec ce qu'elle doit
tenir et son gardien ; c'est la plus simple qui ne laisse aucun trou : chaque pièce a un propriétaire nommé, une
liste d'exigences et d'essais, et rien n'est décidé ici à la place du design qui possède le mécanisme. (17) **Pour le programme
nu, un bouton qui fait le paquet et l'ouvre** (option 2 de la question 23) : écartée par la réponse du mainteneur
(« Une phrase, sans bouton ») ; l'éditeur se serait fermé et rouvert ; avec elle part la création d'un paquet par
l'éditeur lui-même. (18) **Pour le seul programme nu, se relancer à l'ouverture en demandant sa langue au Mac**
(option 3 de la question 23) : écartée par la même réponse ; une exception à la réponse à la question 20 ; avec
elle part toute relance de l'éditeur par lui-même. (19) **Les fonctions du moteur écrites d'abord dans l'éditeur,
puis déplacées** (le texte de la cinquième reprise : le rapport d'une langue de la personne à la table, les
lectures de Windows et de Linux et la règle des variantes, dans `src/system_language.rs` de l'éditeur, que D1 (5)
aurait passées dans une crate), **ou une crate partagée dès maintenant** : l'éditeur, qui ne tourne que sous
macOS, ne les appelle pas : elles y auraient été du code sans appelant ; leur premier preneur, le lot de la lecture
de D2, part avant le service de D1 et hors de la file de l'éditeur : il aurait dû les copier ou toucher aux
fichiers de cette file. **Retenu** : chaque fonction s'écrit une fois, là où elle est appelée d'abord (le rapport
et les lectures au lot de D2, D2 (1) ; la règle des variantes au service de D1, D1 (5)) ; l'éditeur n'écrit que ce
qu'il appelle (17.4, 17.5) ; seule sa lecture de macOS et son regard dans la table peuvent exister deux fois, pour
un temps borné : si le lot de D2 n'est pas fusionné avant le sien, de cette fusion jusqu'à D1 (6), qui les retire
de l'éditeur ; fusionné avant, l'éditeur prend ceux de D2 (17.5) ; la seule fonction qu'il partage, la liste de propriétés, passe sans copie au paquet
d'un jeu (D4 (1)). (20) **L'option `window` de `t3dd_platform`** (LS23) : sans objet, le script de construction
de l'éditeur ne prend plus aucune crate.

**17.14 Ce que cet amendement demande aux autres designs** (texte à reprendre tel quel). **`editeur.md`** : §3.8,
« la langue par `--language` ou celle du système » est complété par « celle du système étant lue comme
`presentation.md` amendement [`017-les-textes-que-le-systeme-dessine-pour-nous-parlent`](017-les-textes-que-le-systeme-dessine-pour-nous-parlent.md) point 17.5 le dit, et les textes du système suivant `presentation.md` 17.6 (sous
macOS, la langue que le Mac donne à l'éditeur) » ; §9, la ligne `editor.language` garde « immédiat » et gagne « pour
les textes du système, `presentation.md` 17.6 » ; les quatre réglages, les deux commandes et l'événement de 17.8
entrent dans ses tables ; le lot `editeur-langues-systeme` entre dans sa file unique (§14.2), précédé, s'il part
avant L2b d'`editeur-reglages.md`, du lot `composants-note-de-ligne` (ci-dessous), et le passage de
l'éditeur au service du moteur y entre comme D1 (6) le dit ; quand l'éditeur passe à `t3dd_ui`, `editor.language`
devient `ui.locale` (un nom, jamais deux, comme ses autres réglages `editor.*` qui deviennent `ui.*`) ; **son
manuel**, quand la page de sa ligne de commande s'écrit (`docs/help/`, en anglais) : `--print-languages` (« prints
the language of the editor's words, the language the system chose for the application and the one the system's own
texts use, then exits ») et une phrase : `-AppleLanguages` est accepté et laissé au système, qui le lit lui-même ;
c'est un détail interne du système, que les essais emploient ; la langue se choisit par `editor.language` ou par
Réglages Système. **`docs/specs/000-etudes/009-editeur/etude-reference.md` §17** (demande au lecteur de specs) : ce que fait l'éditeur étudié pour
les textes du système et sa langue (LS15 : il ne déclare que l'anglais, ses mots changent à chaud), relu dans son
source et reporté en mots propres.

**`editeur-reglages.md`** (la fenêtre Réglages est à lui, `editeur.md` §9, « Dans l'éditeur » ; moyen 3 de la
sixième conformité) : **la note d'une ligne de réglage**. (1) **Ce qu'elle est** : une ligne peut porter une note
d'état, une phrase et au plus un bouton qui joue ce que l'état lui donne (son libellé, et une commande ou une
courte suite de commandes, avec leurs arguments : `editeur-reglages.md` en décide, par exemple une seule commande
de rechargement) ; la
phrase et le bouton ne sont pas des valeurs du réglage : ils viennent de l'état d'une commande, ici
`language.status` (sous son nom du moment, 17.8), lu à l'ouverture de la fenêtre puis à chaque événement
`language.changed` ; sans note, la ligne est celle d'aujourd'hui. (2) **Un mécanisme commun** : le même pour
tout réglage dont un module donne une note ; le moyen par lequel une ligne connaît la commande d'état qui la
nourrit est à `editeur-reglages.md` de le décider (une ligne de plus dans la table « Ce que montre la ligne » de
son §3.5, avec ce qu'elle lit et quand), jamais un cas écrit pour la langue dans la fenêtre. **C'est la même pièce
que la ligne « attend un rechargement » de ce §3.5** (une phrase, « 4 maintenant · 8 après le rechargement de
*module X* », et un bouton, « Recharger le module », qui joue `module.disable` puis `module.enable`, lus dans
`setting.pending.list`) : un
seul composant pour les deux, que L2b écrit une fois (DEC-265, sans doublon). (3) **Sa place** :
la note sous l'aide, sur toute la largeur de la ligne ; son bouton au bout de la note, sous le bouton de fin de
ligne ; le bouton de fin de ligne (« Revenir au global », aujourd'hui le retour au défaut) garde sa place et son
rôle, jamais pris par celui de la note. (4) **Le composant** : `SettingLine` n'a de place que pour le nom, une aide,
le contrôle et le bouton de fin de ligne (§3.5) ; la note s'y ajoute, demandée à l'agent des composants (DEC-265),
dans le lot L2b (`composants-reglages`) ; si `editeur-langues-systeme` part avant L2b, **L2b est coupé en deux** :
sa première part, **`composants-note-de-ligne`**, ne porte que la note (fichiers possédés : le composant de la ligne
de réglage du moment, aujourd'hui `examples/p2-apercu/src/widgets/setting.rs`, et son essai du (5)), écrite par
l'agent des composants, placée dans la file unique d'`editeur.md` §14.2 juste avant `editeur-langues-systeme` ; le
reste de L2b garde sa place et prend la note telle quelle ; la fenêtre ne la
dessine jamais (REG-9, essai `no_file_outside_the_components_draws_anything_itself`). (5) **L'essai qui la garde**,
au lot du composant : `a_setting_line_places_its_note_and_its_button_under_its_help` (fautes : la note dessinée
par la fenêtre ; le bouton de la note à la place du bouton de fin de ligne ; une note montrée sans état ; une
allocation à chaque image). **Son gardien** : l'agent qui conduit, à la validation de cet amendement, la fait
verser dans `editeur-reglages.md` (§3.5, §13.5, §14 L2b) par son architecte, et, si `editeur-langues-systeme`
part avant L2b, le lot `composants-note-de-ligne` dans `editeur.md` §14.2, juste avant lui, avant le départ
d'`editeur-langues-systeme`, qui l'attend (17.10).

**Les quatre demandes du moteur** (voie choisie à la cinquième conformité, 17.13 (16) : cet amendement ne tient que
ce qu'il possède ; chaque demande va au design qui possède le mécanisme, avec ce qu'elle doit tenir ; **les gardiens**
: D1 et D2 sont portées par l'agent qui conduit à la validation du amendement [`014-les-surfaces-du-systeme-dec-275`](014-les-surfaces-du-systeme-dec-275.md), qui les reprend ou les refuse par
écrit ; D3 avec la réserve du §13.11 d'`interface-de-jeu.md` ; D4 est inscrite par l'agent qui conduit, à la
validation de cet amendement, dans le tableau des exigences pour les designs à venir de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et dans
« Ce que `application-native.md` doit établir » de `docs/specs/P7-code-de-jeu/000-presentation-du-chantier/001-chantier-code-de-jeu.md`).

**D1. À `presentation.md` amendement [`014-les-surfaces-du-systeme-dec-275`](014-les-surfaces-du-systeme-dec-275.md) (le module `system_ui`), à sa validation : le service de la langue des
textes du système, pour tout hôte.** Il doit tenir : (1) 17.3 (1) et (3), 17.6 et 17.7 pour tout hôte : sous macOS la
phrase, le bouton, l'état et l'ouverture de Réglages Système (`/usr/bin/open`, l'échéance de réveil, le délai, la
réponse `accepted` ou `refused`) ; sous Windows la pose par FW17 (lot `win32-pont-langue`) selon la règle des
variantes, la langue de l'hôte en tête puis les quatre premières de la personne, une seule règle pour une même valeur,
le vidage par `system_texts = system` seulement ; sous Linux `LANGUAGE`, sous la forme de gettext, dans
l'environnement des seuls programmes que notre code lance, et `session` sous une session en `C` ; ce que `rfd` lance
reste `session`, dit. (2) **Sa surface en 14.8** : `system_ui.language.status`, `system_ui.language.open_system_settings`,
l'événement `system_ui.language.changed`, les réglages `system_ui.language.system_texts`,
`system_ui.language.system_settings_address` (bornée au préfixe `x-apple.systempreferences:`, aucun `-` en tête),
`system_ui.language.open_check_ms`, `system_ui.language.open_wait_ms`, avec les types, défauts, bornes, classes et
prises d'effet de 17.8 ; ses fichiers sous `src/shell/language/**`, que 14.12 retire de ceux de `fenetre-systeme`
(« sauf `src/shell/{header,popup,menu,dialog,notify,drag,tips,language}/**` »), et `src/shell/mod.rs` compté parmi les
fichiers de rangement de `t3dd_system_ui` et de `t3dd_win32_bridge` (règle de partage du §14). (3) **Il démarre sans
table** : un hôte qui ne donne pas de table (D2) a le service de langue `absent`, avec sa raison, dans
`system_ui.language.status` ; `system_ui` démarre quand même (menus, alertes, boîtes, notifications) ; une offre ou
une table absente n'est jamais propagée en échec du module (`core.md` points 132 et 186 (e)). (4) **La table lui
arrive sous la forme que décide D2** ; la plus simple, que cet amendement recommande : une copie que le module
`window` lui donne une fois, à sa préparation (quinze entrées, hors d'une image : aucun coût) ; une possession
partagée seulement en tenant les trois conditions de DEC-115. (5) **La règle des variantes (17.6) s'écrit une
fois, dans ce service**, son premier appelant, avec ses cas (7) ; elle prend le rapport d'une langue à la table là où
D2 l'écrit (D2 (1)), sans copie ; rien n'est pris de l'éditeur ni copié de lui (il n'écrit ni cette règle ni ce
rapport, 17.5) ; ce lot ne dépend d'aucun lot de l'éditeur ; **il attend la fusion du lot de la lecture de D2**
(le rapport à la table et la table de l'hôte). (6) **Le passage de l'éditeur au service** : un
lot de la file unique d'`editeur.md`, après ses pas 3 (`editeur-lien`), 8 (`editeur-fenetre`) et 8a
(`editeur-boutons-systeme`), **et après la fusion du lot de la lecture de D2** (l'éditeur y lit le fait de D2), fusionné avec le lot du service par une seule fusion : jamais deux noms d'une même
commande ; nos mots dans la même langue avant et après ; au même lot, la lecture de macOS de l'éditeur et son
regard dans la table (17.5, essai 9), s'il les a écrits, sont retirés (la fin du double borné de 17.5), l'éditeur lisant le fait de D2, et sa table gagne les formes de
Windows et de gettext dans la forme que D2 décide, puis passe à l'hôte par D2 (2). (7) **Ses essais**, chacun vu rouge sur sa faute : `LANGUAGE`
sous la forme de gettext pour ce que notre code lance (fautes : absent ; l'environnement du processus modifié ;
`follows` sous `C` ; `zh-Hant`, la forme d'Apple) ; `system_texts = system` ne demande rien (fautes : la pose faite ;
la variable donnée) ; le service de macOS, avec les cas et les fautes de l'essai 11 de 17.11, plus `system_choice`
(faute : `follows`) et le programme nu sans bouton ; sous Windows et Linux, `open_system_settings` rend `absent` et
sa raison (faute : une réponse `ok` hors de macOS ; ce cas, que l'éditeur ne compile pas, est ici seulement) ; la variante de la personne et la coupe à cinq (fautes : six
langues au pont ; deux listes pour une même valeur ; la liste vidée au retour au « système ») ; **la règle des
variantes**, sur une table donnée (les cas tirés de l'essai 9 de 17.11, que l'éditeur n'appelle pas) : Windows,
langue de l'hôte le chinois, la personne `["zh-TW", "en-US"]` → `zh-TW` ; la personne `["fr-FR"]` → `zh-CN` (la
forme de Windows du premier identifiant, `zh-Hans`) ; le portugais, `["pt-PT"]` → `pt-PT`, `["fr-FR"]` → `pt-BR` ;
Linux, le chinois, `LANG=zh_HK.UTF-8` → `zh_HK` ; `LANG=fr_FR.UTF-8` → `zh_CN` (fautes : la forme d'Apple rendue,
`zh-Hant` ; la variante de la personne perdue, `zh-TW` → `zh-CN` ; une forme écrite dans le code au lieu de la
table ; le codage gardé, `zh_HK.UTF-8`) ; l'éditeur n'a plus que
les noms du service (fautes : une commande, une ligne d'exemple ou un réglage `editor.language.*` gardé) ; **sans
table, `system_ui` démarre** (faute : il ne démarre pas). (8) 14.6, la ligne « alerte », colonne Windows, « boutons aux
libellés du système (Oui, Non, Annuler, dans la langue du système) » devient « boutons aux libellés du système (Oui,
Non, Annuler), dans les langues du processus (amendement [`017-les-textes-que-le-systeme-dessine-pour-nous-parlent`](017-les-textes-que-le-systeme-dessine-pour-nous-parlent.md), 17.6) ».

**D2. À `core.md` (amendement [`024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement`](024-ce-que-le-premier-temps-de-presentation-l1-a-code-autrement.md), point 177), à `reglages.md` (§3.6) et au module `window` de ce design : la langue
du système dans le moteur.** Il doit tenir : (1) **la lecture de 17.5** (macOS : la première des
`preferredLocalizations` de l'application ; Windows : la liste de la personne par `sys-locale` ; Linux : l'ordre de
gettext), une fois à l'ouverture, par le module présent dans tout hôte fenêtré, jeu compris (`window`), rapportée à la
table de l'hôte. **Ces lectures et ce rapport s'écrivent une fois, dans le lot de cette lecture**, leur premier
appelant (moyens 1 et 2 de la sixième conformité : l'éditeur ne les appelle pas, il ne les écrit donc pas, 17.5) :
le rapport d'une langue de la personne à la table, par l'identifiant, puis par la langue seule, la région et le
codage retirés (`zh-TW`, `zh_HK.UTF-8`) ; le service de D1 le prend de là pour la règle des variantes (D1 (5)) ; D2
décide du module ou de la crate qui les porte (`t3dd_system_ui` dépend déjà de `t3dd_platform`, 14.1) ; une crate
neuve, s'il en faut une, est en couche 2 (Plateforme), hors du socle, prise par `path` (`{ path = "../<nom>" }`),
avec sa ligne dans `tools/crates.tsv` et la carte régénérée ; elle compte dans le poids du module qui la prend.
**L'éditeur prend ces fonctions de là pour macOS** si ce lot est fusionné avant `editeur-langues-systeme` (17.5). **La table d'un hôte porte, pour chaque identifiant, ses formes
d'Apple, de Windows et de gettext** (17.3 (4), 17.6), dans la forme que D2 décide. (2) **La table donnée par l'hôte
au lancement** par le point 177 : le programme de l'hôte la met dans
`HostLaunch.host_offers` ; un seul module la déclare par `takes_from_host(name)` et la prend par
`take_host_offer(name)` (le point 131 refuse deux preneurs, `module.offer_taken_twice`) ; la phrase « Aucun lot de la
fenêtre n'en dépend » du point 177 est complétée, non retirée : « Aucun lot du chemin de la première fenêtre n'en
dépend ; le lot de la lecture de la langue en dépend » ; les lots `core-L6b` et `core-L7b` passent avant le lot de
la lecture ; ce lot ne dépend d'aucun lot de l'éditeur. (3) **Ce que lisent `ui.locale` et `system_ui`, par les faits** : chaque
fait a sa ligne de nom exact dans `KNOWN_FACTS` (`crates/t3dd_settings/src/fact.rs`), fournisseur `window`, écrite par
le lot qui publie, par exception sur ce fichier (comme `display.*` : `core.md` points 96 et 161, `reglages.md`
amendement [`022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design`](022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design.md) point 1), et son nom dans `fact_names` ; jamais dans la famille `platform.a11y.*`, dont le fournisseur
est la façade (`module.fact_not_its_own`) ; leurs valeurs sont des `FactValue` : la langue choisie et la langue de
repli en `Text` ; **la liste des codes n'a pas de `FactValue`** : soit `reglages.md` §3.6 gagne un type de liste de
textes, soit la liste n'est pas un fait et passe avec la table à `system_ui` (D1 (4)) et à `ui` (par la même forme) :
à trancher par `reglages.md`, la seconde est la plus simple ; `FactValue::Absent` ne porte pas de raison : la raison
d'une absence (« aucune table donnée », « lecture impossible ») se lit dans l'état d'une commande du module
(`window.status`) et dans le journal, jamais dans le fait. (4) **Un hôte sans table** : les faits sont absents, et
rien ne tombe. (5) **Ses essais** : la lecture faite une fois (faute : une seconde lecture pendant la séance ; `LANG`
lue sous macOS) ; **le rapport à la table et les lectures de Windows et de Linux**, fonctions pures, toutes les
cibles (les cas tirés de l'essai 9 de 17.11, que l'éditeur n'appelle pas) : macOS, les identifiants choisis `pt`
et `pt-PT` → portugais, `zh-Hans` et `zh-Hant` → chinois ; Windows, `["de-CH", "fr-FR"]` → `de` (par la langue
seule), `["zh-TW"]` et `["zh-HK"]` → chinois, `["pt-PT"]` → portugais, `["nl-NL", "fr-FR"]` → `fr`, liste vide →
repli ; Linux, `LANGUAGE=zh_TW` avec `LANG=fr_FR.UTF-8` → chinois, `LANGUAGE=nl:de` avec `LANG=fr_FR.UTF-8` → `de`,
`LANGUAGE=de` avec `LC_ALL=C` → repli, `LC_MESSAGES=it_IT` sans `LANGUAGE` → `it`, `LANG=POSIX` → repli (fautes :
la région non retirée ; la seule première entrée lue ; `LANGUAGE` lue sous `C` ; `LANG` lue avant `LC_ALL` ; la
seule première langue de `LANGUAGE` ; `pt-PT` ou `zh-Hant` non rapportés à leur langue) ; la table donnée par l'essai (faute : une table écrite dans une crate du moteur) ; deux modules qui
prennent l'offre de l'hôte, refusés au lancement ; un fait sans sa ligne dans `KNOWN_FACTS`, refusé
(`module.fact_unknown`) ; sans table, les faits absents et `window` qui démarre. (6) **Ses dépendances** : `sys-locale`
0.3.2 pour la cible Windows (autorisée par le mainteneur le 2026-12-03 ; 14.11, la liste unique des dépendances neuves
des deux designs, la gagne : crates.io, MIT OR Apache-2.0, 15 072 octets, aucune dépendance sous Windows), sa ligne
dans `[workspace.dependencies]` du `Cargo.toml` racine (règle 04, point 3), et `objc2-foundation` (`NSBundle`,
`NSArray`) pour macOS.

**D3. À `interface-de-jeu.md`** (un seul propriétaire par chose, 14.16) : (a) la langue de nos mots dans le moteur est
`ui.locale` ; c'est elle que `system_ui` lit comme « la langue de l'éditeur ou du jeu » (D1) ; dans l'éditeur,
`editor.language` en tient lieu jusqu'à son passage à `t3dd_ui`, où elle devient `ui.locale` ; (b) la règle de
`ui.locale`, « la langue du système », se lit dans le fait que publie `window` (D2), jamais par une lecture à elle ;
(c) son repli, « sinon `fr` (référence de la charte) », devient « sinon la langue de repli de la table des langues de
l'hôte » : pour l'éditeur, l'anglais (`labels.rs` l. 69) ; pour un jeu, celle de son projet (D4) ; la charte garde le
français comme langue de référence de ses maquettes ; (d) la ligne « alerte » de son tableau des surfaces, « sous
Windows, les libellés du système (Oui, Non, Annuler, dans la langue du système) », devient « sous Windows, les
libellés du système (Oui, Non, Annuler), dans les langues du processus (`presentation.md` amendement [`017-les-textes-que-le-systeme-dessine-pour-nous-parlent`](017-les-textes-que-le-systeme-dessine-pour-nous-parlent.md), 17.6) » ;
(e) « les langues livrées » de `ui.locale` sont les codes de la table de l'hôte, tels que D2 les donne à lire, jamais
une autre liste ; `ui` ne prend pas lui-même l'offre de l'hôte. **Ce que le mainteneur valide avec
`interface-de-jeu.md`** : l'agent qui conduit inscrit dans son §13.11 que le repli de `ui.locale` passe du français à
la langue de repli de la table de l'hôte : pour l'éditeur et pour un jeu dont le projet garde l'anglais, une personne
dont la langue n'est pas dans la table voit l'anglais au lieu du français.

**D4. À `application-native.md`** (P7, crate `t3dd_bundle` : ce qu'est un jeu livré, son paquet et ses réglages ; à
son écriture) **et aux hôtes d'iOS, d'iPadOS, d'Android et des consoles.** Il doit tenir : (1) le paquet d'un jeu
déclare les langues du projet comme 17.4 le fait pour l'éditeur (`CFBundleLocalizations` et sa langue de
développement sous macOS, iOS et iPadOS ; `localeConfig` sous Android) ; sous Apple, par la fonction de l'éditeur
qui écrit la liste de propriétés (`src/app_facts.rs`, 17.4), écrite une fois : elle reçoit les identifiants et le
repli en arguments (ceux de la table du projet, (2)), et passe telle quelle dans `t3dd_bundle`, sans copie et sans
dépendance ; elle est retirée de l'éditeur au même lot (un lot de la file de l'éditeur à ce moment), l'éditeur la
prenant par sa dépendance à `t3dd_bundle` et son script de construction par un `#[path]` vers le même fichier, sans
dépendance de construction (C-1 inchangé), la ligne `cargo::rerun-if-changed` du script suivant le fichier à son
nouveau chemin ; (2) **la
table des langues d'un jeu est une donnée du projet** : un fichier du projet, à côté de ses traductions, qui porte les
codes, les identifiants pour le système sous leurs trois formes, les noms et **la langue de repli** ; pas un réglage
(sa forme imbriquée n'est pas un type de `reglages.md` §3.3) ; le programme de l'hôte du jeu la lit au lancement et la
donne comme D2 (2) ; (3) **une seule source pour la langue de repli d'un jeu : le champ de repli de cette table** ;
aucun réglage ne la double ; la langue de développement du paquet (au build), `ui.locale` et la lecture de la langue
du système (au lancement) lisent tous ce champ ; un changement prend effet au build suivant pour le paquet, au
lancement suivant pour les mots ; un projet neuf part de l'anglais, comme l'éditeur ; (4) un jeu dont la langue
choisie diffère de celle du système suit 17.6 et « Les autres plateformes » de 17.2 ; (5) l'export web (P8b) ne reçoit
que la langue de la page, ce que le web fait déjà (17.12).

**17.15 Ce qui n'a pas pu être vérifié.** *À vérifier au lot* (chacun tranché par l'essai ou la passe nommés ; si
l'essai échoue, le lot s'arrête et revient à l'architecte) : que la CoreFoundation livrée avec macOS 27 se conduise
comme sa source ouverte (essai 3) ; les deux clés seules, dans la section du programme nu, suffisent à AppKit : **mesuré**
(LS22), l'essai 3 le garde ; **que la liste « Applications » de Langue et région propose l'éditeur, et ses quinze langues** (une passe
à la main sur le paquet ; avec la réponse à la question 20, c'est la seule voie sous macOS pour donner une autre
langue aux textes du système) ; **que le programme nu n'y entre pas** (une passe à la main ; s'il y entre, le lot
s'arrête et revient à l'architecte, puis au mainteneur : la réponse à la question 23 ne se change pas sans lui) ; que l'adresse de `editor.language.system_settings_address` ouvre bien Langue et région
sous macOS 27 (une passe à la main ; sinon la phrase, qui donne toujours le chemin, suffit, et le défaut du réglage
change) ; qu'AppKit ajoute ou non ses entrées à nos menus (17.2) ; au départ de `fenetre-boites-fichiers`, si son
`zenity` sans portail est le sien ou celui de `rfd` (17.6) ; sous Windows, ce qu'il accepte pour le chinois traditionnel (`zh-TW` ou `zh-Hant`, essai 7), que la boîte commune et
le menu de la fenêtre suivent les langues du processus, et que le menu d'ancrage n'est pas de notre processus (essai 7 et la porte).

**17.16 Les questions 21 et 23.** **La question 21 est répondue** (2026-12-03, « La variante proche », option 1) :
17.4 la tient par ses dix-sept identifiants. Le texte de son option 1 nommait `pt` et `zh` seuls ; mesuré (LS22),
ces deux-là ne la tenaient pas (le chinois traditionnel tombait sur l'anglais, le portugais du Portugal avait les
textes du Mac en portugais du Brésil) ; les identifiants de 17.4 rendent exactement ce que l'option décrivait (nos
mots les plus proches, les textes du système dans la variante de la personne) : la réponse tient, aucune question
neuve ; l'agent qui conduit le dit au mainteneur. **La question 23 est répondue** (2026-12-03, « Une phrase, sans
bouton », option 1 ; la question 22 est celle de 16.17) : 17.6 et 17.7 la suivent ; ses options 2 et 3 sont en
17.13 (17) et (18) ; aucun lot ne l'attend plus.

**17.17 Les reprises après la conformité, écart par écart.** **G1** : la lecture des langues de la personne passe par
`sys-locale` (sûre, LS10) ; FW17 ne garde que la pose, le vidage et la relecture des langues du processus ; la
recherche est écrite avec ses adresses et sa date (17.9). **M1** : le programme nu ne reçoit que ses deux clés de
langue, sans identifiant : la garde de 14.10 tient sans changer (17.4, essai 1). **M2** : plus d'`objc2-app-kit` ni
de `NSWorkspace` ; Réglages Système s'ouvre par `/usr/bin/open` (17.6, 17.13 (11)) ; les options de
`objc2-foundation` ajoutées sont dites avec ce qu'elles tirent (17.5). **M3** : chaque fichier nommé à un seul lot,
les lignes partagées sous la règle du §14, la file unique de l'éditeur, l'exclusion demandée à `fenetre-systeme`,
le retrait des noms de l'éditeur dans un lot de sa file (17.10, 17.14). **M4** : une faute posée par essai ; les
essais 9 à 11 neufs ; le lanceur des essais 3 et 4 (a) nommé, un essai de Cargo, sans script (17.11). **M5** :
l'argument de l'éditeur de liens réservé à macOS, `rerun-if-changed`, la clé `build-script`, C-1 mesuré (17.4,
17.10, 17.12). **M6** : ce que `rfd` lance garde la langue de la session, dit ; l'essai 8 borné à ce que notre code
lance (17.2, 17.6, 17.11). **M7** : la commande dit « acceptée » ou « refusée », jamais quel volet (17.6, 17.8).
**M8** : iOS, iPadOS, Android, consoles, Apple TV et casque (17.2, « Les autres plateformes »). **M9** : ce que
montrent les autres applications est dit déduit ; la phrase bornée aux applications de bureau lues (17.12, LS15).
**Mineurs** : (1) la table du réglage complète, et sa réponse « sans effet » sous macOS (17.8) ; (2) les deux lignes
`pub mod` sous la règle de partage du §14 (17.10) ; (3) l'en-tête des sources, LS4 au commit, LS14 et LS15 datés par
version et commit (17.0) ; (4) gettext sourcé (LS20) et suivi par nos mots (17.5) ; (5) 14.6 accordé par une demande
(17.14) ; (6) la question 21 ; (7) l'adresse devient un réglage (17.8) ; (8) l'événement et le cas sans fenêtre
(17.8) ; (9) `-AppleLanguages` et le manuel (17.10, 17.14) ; (10) qui valide quoi, et l'attente du amendement [`014-les-surfaces-du-systeme-dec-275`](014-les-surfaces-du-systeme-dec-275.md)
(en-tête) ; (11) `t3dd_platform` sur `develop` et sur la branche de l'éditeur (17.4) ; (12) une seule liste, les noms
des langues dans la table (17.3 (4), 17.7).

**Après la seconde conformité.** **G1** : dix-sept identifiants pour quinze langues (`pt`, `pt-PT`, `zh-Hans`,
`zh-Hant`), mesurés (LS22) ; la table porte plusieurs identifiants par langue ; essais 3 et 9 réécrits, `zh-Hant-HK`
ajouté (17.3 (4), 17.4, 17.11, 17.16). **M1** : le corps suit les deux réponses du 2026-12-03 (la question 21,
`sys-locale` autorisé) ; les options 2 et 3 de la question 21 en 17.13 (13) et (14). **M2** : à 16.17 (sa question
devient la 22), pas à cet amendement. **M3** : la lecture de « la langue du système » a sa maison dans le moteur (le
module `window`, le fait `platform.language.system`), le service de macOS dans `system_ui` ; `editeur-langues-passage`
fusionné avec `fenetre-langue-systeme` par une seule fusion : jamais deux noms (17.5, 17.8, 17.10). **M4** :
`interface-de-jeu.md` accordé par une demande sur ses quatre points (17.14). **M5** : l'adresse bornée au préfixe
`x-apple.systempreferences:`, aucun `-` en tête (17.8, essai 11). **M6** : le programme nu n'a pas de bouton ; sa
phrase est la question 23 (17.6, 17.16). **Mineurs** : (1) les noms d'exemple réels (`general.*`) et leur passage
aux noms d'`editeur.md` (17.8) ; (2) Linux en `C` avec une langue choisie : `session`, jamais `follows` (17.6,
essai 8) ; (3) les seize lignes des défauts (17.12) ; (4) l'échéance de réveil pendant une demande et ses deux
réglages (17.6, 17.8) ; (5) un essai, un lot, un fichier ; les essais 12 et 13 neufs (17.10, 17.11) ; (6)
`sys-locale` au `Cargo.toml` racine et à 14.11 (17.10, 17.14) ; (7) `open` sans session graphique, à vérifier au
lot (17.8) ; (8) cinq langues au plus sous Windows (17.6, essai 7).

**Après la troisième conformité.** **M1** : le corps suit la réponse à la question 23 (en-tête, 17.6, 17.10,
17.15, 17.16, son titre) ; ses options 2 et 3 en 17.13 (17) et (18). **M2** : la règle des variantes, une fois,
pour Windows et Linux ; les trois formes de chaque identifiant dans la table ; essais 7, 8, 9 et 15 (17.3 (4),
17.6, 17.11). **M3** : le contrat `LanguageTable`, offert par l'hôte au module `window`, lu par `ui.locale` et
`system_ui` ; le fait et sa forme ; l'essai 12 nourri par une table donnée ; la demande à `interface-de-jeu.md`
complétée (e) (17.5, 17.14). **M4** : `editeur-langues-passage` attend les pas 3, 8 et 8a ; la lecture du moteur
part seule dans `fenetre-langue-lecture` ; ce que la fusion unique fait attendre est dit et accepté (17.10, 17.13
(19)). **M5** : l'essai 14 du service de macOS dans `system_ui` (17.11). **Mineurs** : (1) l'exception de la file
unique de l'éditeur dite (17.10) ; (2) les noms du moteur, la demande à 14.8 et celle du fait à `reglages.md` (17.8,
17.14) ; (3) l'essai 13 cherche aussi les quatre réglages `editor.language.*` ; (4) la coupe à cinq essayée dans
`system_ui` (essai 15), l'essai 7 garde le refus de six ; (5) l'essai 3 couvre les quinze langues ; (6) la
dépendance de construction sans le module `window`, C-1 remesuré (17.4, 17.12, LS23) ; (7) une seule règle sous
Windows pour le « système » (17.6, essai 15) ; (8) les deux délais « à mesurer au lot » (17.8) ; (9)
`project.languages.fallback` demandé à l'export (17.14). **La réserve sur le repli de `ui.locale`** : inscrite dans
ce que le mainteneur valide avec `interface-de-jeu.md` (17.14).

**Après la quatrième conformité.** **M1** : la table passe par le point 177 de `core.md` (`HostLaunch.host_offers`,
`takes_from_host`, `take_host_offer`), un seul preneur, `window` ; `ui` lit trois faits, `system_ui` une vue offerte
par `window` à un seul preneur ; `core-L6b` et `core-L7b` dans « Attend » ; la ligne d'enregistrement de
`src/module.rs` nommée ; la demande à `core.md` ; la faute « deux preneurs » à l'essai 12 (17.5, 17.10, 17.11,
17.14). **M2** : la voie la plus simple, une petite crate sans dépendance, `t3dd_languages`, qui porte les fonctions
pures et le contrat ; l'option `window` écartée (17.4, 17.10, 17.12, 17.13 (20)). **M3** : la table et le repli d'un
jeu demandés à `application-native.md` (P7) ; la table, une donnée du projet ; le repli, un réglage `SettingText`
borné aux codes de la table ; l'export web seulement pour la langue de la page (17.14). **Mineur** : plus de
`src/window/mod.rs` : la lecture vit dans `crates/t3dd_platform/src/language.rs`, rangée par une ligne de
`src/lib.rs` (17.10, 17.11, 17.14).

**Après la cinquième conformité** (la voie : 17.13 (16) ; les paragraphes précédents disent le texte de leur
date : les lots `fenetre-langue-lecture`, `fenetre-langue-systeme` et `editeur-langues-passage`, la crate
`t3dd_languages`, les faits `platform.language.*` et la vue qu'ils nomment ne sont plus dans cet amendement, et leurs
essais 8, 10, 12 à 15 sont passés aux demandes D1 et D2). **M1** (la crate en couche 0) : plus de crate ; les
fonctions pures restent dans l'éditeur, lues par `#[path]` ; une crate future est en couche 2, hors du socle (D1
(5)). **M2** (les trois faits) : retirés d'ici ; D2 (3) dit ce que des faits doivent tenir (`KNOWN_FACTS`,
fournisseur `window`, `FactValue::Text`, aucune liste, aucune raison dans le fait, `module.fact_unknown`). **M3**
(la vue) : retirée ; D1 (4) recommande une copie faite une fois, ou DEC-115 ; D1 (3) : sans table, `system_ui`
démarre, avec son essai. **M4** (la demande sans gardien ; deux places pour le repli) : D4 a son gardien (ETAT et le
brief de P7) ; une seule source, le champ de repli de la table du projet, et sa prise d'effet (D4 (3)).
**Mineurs** : (1) plus de lot de lecture dans cet amendement, donc plus d'attente de la file de l'éditeur ; D2 (2)
dit que le lot de la lecture ne dépend d'aucun lot de l'éditeur ; (2) `takes(from, name)` et la crate prise par
`path` : D1 (5) et D2 (2) écrivent les formes exactes ; la vue n'existe plus.

**Après la sixième conformité** (`…-6-2026-12-03.md` ; le paragraphe précédent dit le texte de sa date :
`src/system_language.rs` et le passage des fonctions de l'éditeur dans une crate par D1 (5) ne sont plus dans cet
amendement). **M1** (le code sans appelant des deux côtés de `#[path]`) : l'éditeur, macOS seul, n'écrit que ce
qu'il appelle ; `src/languages.rs` n'a que des données, en n-uplets, lues par les deux côtés ; `src/app_facts.rs`
une seule fonction, appelée par `bundle.rs` et par `build.rs` ; le choix de l'argument de l'éditeur de liens reste
dans `build.rs`, vu par le critère de fin ; la table de l'éditeur ne porte que les formes d'Apple ;
`src/system_language.rs` retiré : la lecture de macOS et le regard dans la table vont dans `src/labels.rs`, sous
`#[cfg(target_os = "macos")]` ; la règle des variantes, les lectures de Windows et de Linux et leurs cas de l'essai
9 deviennent des exigences de D1 (5) et (7) et de D2 (1) et (5) ; aucun `#[expect(dead_code)]` (17.3 (4), 17.4,
17.5, 17.6, 17.10, 17.11). **M2** (d'où viennent les fonctions pures) : chacune s'écrit une fois, là où elle est
appelée d'abord : le rapport et les lectures au lot de D2, la règle des variantes au service de D1, qui prend le
rapport de D2 ; aucun ne dépend de la file de l'éditeur ; au passage de D1 (6), l'éditeur perd sa lecture de macOS ;
la liste de propriétés passe sans copie au paquet d'un jeu (D4 (1)) ; 17.4 et 17.13 (19) accordés. **M3** (la
fenêtre Réglages est à `editeur-reglages.md`) : une demande à `editeur-reglages.md` en 17.14 (la note d'une ligne :
ce qu'elle est, un mécanisme commun, sa place sous l'aide et jamais à celle du bouton de fin de ligne, le composant
demandé à l'agent des composants, l'essai qui la garde, son gardien) ; le lot l'attend (17.7, 17.10). **Mineurs** :
(1) `app_facts.rs` dans la ligne D10 (17.12) ; (2) 17.3 (1) accordé à 17.6 (la langue demandée aussi au
« système ») ; (3) le programme nu dans la liste « Applications » arrête le lot, qui revient à l'architecte puis au
mainteneur (17.15) ; (4) les citations du code de l'éditeur datées au même commit, `28cb2ecf` d'`apercu/relecture`
(17.1 ; `follow_language` à la l. 3597, 17.6 ; les autres lignes citées sont les mêmes qu'à `30d3a5e8`) ; (5) la
phrase du point 177 complétée, non retirée (D2 (2)) ; (6) la pose de la langue sous Android : son propriétaire
(ce design, `t3dd_android_bridge`), l'exigence et l'essai à écrire (17.2, « Les autres plateformes ») ; (7)
`win32-pont-langue` attend aussi D1 reprise par la validation du amendement [`014-les-surfaces-du-systeme-dec-275`](014-les-surfaces-du-systeme-dec-275.md) (17.10) ; chaque morceau de
`-sectcreate` passé seul par `-Xlinker` (17.4).

**Après la septième conformité** (`…-7-2026-12-03.md`). **M1** (l'éditeur ne compile que sous macOS) : les deux
lignes `mod` neuves sous `#[cfg(target_os = "macos")]` comme les autres ; l'essai 1 dit « macOS » ; « ailleurs »
retiré de 17.5, de la ligne de `open_system_settings` en 17.8 et de l'essai 11, renommé
`open_system_settings_opens_the_address_of_the_setting` ; la réponse `absent` hors de macOS et sa faute sont dans
D1 (7) seulement. **Mineurs** : (1) la phrase de la crate neuve passe de D1 (5) à D2 (1) ; (2) D1 (5) et D1 (6)
attendent la fusion du lot de la lecture de D2 ; (3) 17.13 (12) renvoie à D2 (1) ; (4) la liste de propriétés
reçoit les identifiants et le repli en arguments, et le chemin de `build.rs` après son passage dans `t3dd_bundle`
est dit (un `#[path]` vers le même fichier, sans dépendance de construction) (17.4, D4 (1)) ; (5) le lot qui livre la
note avant L2b est nommé, `composants-note-de-ligne`, avec ses fichiers, son essai et sa place dans la file ; (6) la
note est la même pièce que la ligne « attend un rechargement » d'`editeur-reglages.md` §3.5 : un seul composant ;
(7) si le lot de D2 est fusionné avant, l'éditeur prend la lecture et le regard de D2 ; sinon le double est borné,
jusqu'à D1 (6) qui le retire (17.5, 17.13 (19)) ; (8) sous Android, pourquoi rien n'est posé au « système », et
l'essai écrit au lot de l'amendement qui portera la pose (17.2).

**Après la huitième conformité** (`…-8-2026-12-03.md`). **M1** (Android) : la phrase fausse sur `localeConfig` est
retirée (le paragraphe précédent dit le texte de sa date) ; rien n'est décidé ici pour le « système » ; seule
l'exigence que l'amendement futur devra tenir est écrite (17.3 (1)), avec les deux faits connus (sans pose,
l'application suit toute la liste du système ; une pose s'inscrit dans les réglages d'Android) et la voie (b) du
rapport comme piste `[à vérifier]` ; la faute « une langue posée au « système » » est retirée de l'essai (17.2).
**Mineurs** : (1) l'essai 9 demandé seulement si la lecture est écrite dans l'éditeur, dans les deux colonnes du
lot (17.10) ; (2) l'éditeur prend la lecture de D2 par la crate que D2 choisit, une ligne de `Cargo.toml` de plus si
ce n'est pas `t3dd_platform` (17.5, 17.10) ; (3) `cargo::rerun-if-changed` suit `app_facts.rs` à son nouveau chemin
(17.4, D4 (1)) ; (4) le bouton de la note joue une commande ou une courte suite de commandes, au choix
d'`editeur-reglages.md` (17.14) ; (5) `composants-note-de-ligne` versé aussi dans `editeur.md` §14.2, par la
demande à `editeur.md` et par le gardien (17.14).

**Après la neuvième conformité** (`…-9-2026-12-03.md` : aucun grave ni moyen). **Mineurs** : (1) la piste
d'Android dit aussi que l'amendement futur dira quand retirer la pose et comment un choix fait dans les réglages
d'Android se distingue de la nôtre (17.2) ; (2) « (un lot de la file de l'éditeur à ce moment) » remis juste après
« retirée de l'éditeur au même lot » (D4 (1)).

**Question 20 (amendement [`017-les-textes-que-le-systeme-dessine-pour-nous-parlent`](017-les-textes-que-le-systeme-dessine-pour-nous-parlent.md) ; répondue le 2026-12-03 : option 3, la réponse sous les options ; le texte de la
question est gardé tel qu'il a été posé) : sous macOS, quand la langue choisie dans l'éditeur diffère de celle du système, comment
les menus et fenêtres que dessine le système la rejoignent-ils ?** Le système ne permet pas de les changer pendant
que l'éditeur tourne ; nos propres mots changent aussitôt dans tous les cas.

1. **(Recommandée) Dès l'ouverture suivante, l'éditeur se rouvre seul une fois** (17.6) : au lancement, si les deux
   langues diffèrent, l'éditeur se relance aussitôt, avant de montrer une fenêtre, en demandant au système sa langue
   pour ce lancement seulement ; rien n'est écrit dans les réglages du système ; un bouton « Relancer maintenant »
   dans la fenêtre Réglages. Coût : un démarrage de plus, seulement dans ce cas (mesuré au lot) ; un réglage
   (`editor.language.restart_at_opening`) l'éteint.
2. **Écrire la langue choisie dans les réglages du système propres à l'éditeur**, comme le fait la liste
   « Applications » de Langue et région : pas de relance, le choix se voit aussi dans Réglages Système ; mais Apple dit
   que cette clé n'est pas une interface et que ce choix appartient à la personne (LS6), et deux endroits gardent la
   même langue et peuvent se contredire.
3. **Laisser le système décider** : les menus et fenêtres du système suivent seulement la langue donnée à l'éditeur
   dans Réglages Système (ce que fait Chrome sous macOS, et ce que conseille Apple) ; quand la langue de l'éditeur
   diffère, la fenêtre Réglages le dit et ouvre Réglages Système d'un bouton. Le plus simple, mais deux langues à
   l'écran tant que la personne n'a pas fait ce second geste.

**Réponse du mainteneur au questionnaire (2026-12-03) : « Laisser le Mac décider » (option 3).**

**Question 21 (amendement [`017-les-textes-que-le-systeme-dessine-pour-nous-parlent`](017-les-textes-que-le-systeme-dessine-pour-nous-parlent.md), 17.16 ; répondue le 2026-12-03 : option 1, la réponse sous les options ; le texte de la
question est gardé tel qu'il a été posé ; ses identifiants sont corrigés en 17.4, mesure LS22) : une personne dont le système est en portugais du Portugal, ou en
chinois traditionnel : dans quelle langue l'éditeur lui parle-t-il ?** Nos mots portugais sont ceux du Brésil
(« Arquivo ») et nos mots chinois sont en caractères simplifiés (« 文件 ») ; le choix vaut pour nos mots et pour les
textes du système (17.4), sur toutes les plateformes.

1. **(Recommandée) Nos mots les plus proches** : l'éditeur déclare au système le portugais et le chinois sans
   variante (`pt`, `zh`) ; la personne voit nos mots du Brésil ou en caractères simplifiés, et les textes du système
   dans la variante que le système choisit (sans doute la sienne, vérifié par l'essai 3). C'est ce que fait
   l'éditeur aujourd'hui pour ses mots (il reconnaît une langue à ses deux premières lettres, `labels.rs` l. 86 à 96) :
   rien ne change pour elle.
2. **L'anglais, ou sa langue suivante** : l'éditeur déclare `pt-BR` et `zh-Hans` seulement ; une personne en
   portugais du Portugal ou en chinois traditionnel voit l'éditeur et les textes du système dans la langue suivante
   de sa liste que l'éditeur a, sinon en anglais. Plus exact, mais elle perd une langue qu'elle lit, ce qu'elle a
   aujourd'hui.
3. **Deux langues de plus** (portugais du Portugal, chinois traditionnel) traduites dans la table ; d'ici là,
   l'option 1.

**Réponse du mainteneur au questionnaire (2026-12-03) : « La variante proche (Recommandé) » (option 1).**

**Réponse du mainteneur au questionnaire (2026-12-03), téléchargement de `sys-locale` 0.3.2 (crates.io, 15 Ko, MIT OR Apache-2.0, pour la seule cible Windows, 17.9) : « Oui, l'autoriser (Recommandé) »** ; téléchargée au lot qui la prend.

**Question 23 (amendement [`017-les-textes-que-le-systeme-dessine-pour-nous-parlent`](017-les-textes-que-le-systeme-dessine-pour-nous-parlent.md), 17.16 ; répondue le 2026-12-03 : option 1, la réponse sous les options ; le texte de la
question est gardé tel qu'il a été posé ; la question 22 est celle de 16.17) : sous macOS, l'éditeur lancé comme
programme nu (`cargo run`, `target/release/…`, comme vous le lancez aujourd'hui), quand la langue choisie dans
l'éditeur diffère de celle du Mac, que doit-il dire ?** Le Mac ne laisse choisir la langue d'une application dans
Réglages Système que pour une application en paquet (`.app`) : le programme nu n'y entre pas, et il prend la première
de vos langues que l'éditeur connaît. Votre réponse à la question 20 tient dans tous les cas : le Mac décide ; nos
propres mots changent aussitôt.

1. **(Recommandée) Une phrase propre au programme nu, sans bouton** : « Lancé sans paquet, l'éditeur prend pour les
   menus et fenêtres du Mac la première de vos langues qu'il connaît (« Français »). Pour leur donner une autre
   langue, ouvrez-le par son paquet (`--app-bundle`). » Rien d'autre n'est fait ; dans le paquet, la phrase et le
   bouton « Ouvrir Réglages Système » de 17.7.
2. **La même phrase, et un bouton qui fait le paquet et l'ouvre** à la place du programme nu (l'option `--app-bundle`
   jouée pour vous, dans un dossier de votre choix) : un geste de moins, mais l'éditeur se ferme et se rouvre, ce que
   votre réponse à la question 20 écartait.
3. **Pour le seul programme nu, l'éditeur se relance une fois à l'ouverture en demandant sa langue au Mac** (l'option
   1 de la question 20, limitée au programme nu, qui sert aux essais) : les menus du Mac suivent la langue de
   l'éditeur dès l'ouverture, sans réglage à faire ; une exception à votre réponse à la question 20.

**Réponse du mainteneur au questionnaire (2026-12-03) : « Une phrase, sans bouton (Recommandé) » (option 1).**
