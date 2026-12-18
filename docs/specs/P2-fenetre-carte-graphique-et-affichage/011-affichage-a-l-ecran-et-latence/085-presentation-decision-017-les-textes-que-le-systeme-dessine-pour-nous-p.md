# presentation — amendement 17
Index : [presentation.md](011-presentation-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

**Amendement 17, « Les textes que le système dessine pour nous parlent la langue de l'éditeur » (2026-12-03 ;
écrit par l'architecte, validé par DEC-233 après neuf lectures de sa conformité, ses écarts versés ; question 20 répondue le 2026-12-03, « Laisser le Mac décider » (option 3),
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
mainteneur a relevé, sans capacité que la personne n'ait déjà (les amendements 15 et 16 ajoutaient une manière
de voir l'en-tête, d'où DEC-281) ; la fonction `unsafe` FW17 suit DEC-086 : son dossier est 17.9, et l'inscription
de la crate dans `tools/frontieres-autorisees.txt` reste à l'agent qui conduit, au départ de `win32-pont-langue`.
**Le lot `win32-pont-langue` attend en plus la validation de l'amendement 14**, dont il prend la crate-frontière de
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

