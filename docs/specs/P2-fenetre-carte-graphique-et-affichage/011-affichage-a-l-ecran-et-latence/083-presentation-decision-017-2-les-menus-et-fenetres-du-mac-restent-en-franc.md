# presentation — amendement 17, suite 2
Index : [presentation.md](011-presentation-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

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
| `win32-pont-langue` | FW17 et ses marques PW | `crates/t3dd_win32_bridge/src/shell/language.rs` (neuf, avec l'essai 7) ; une ligne `mod language;` dans `crates/t3dd_win32_bridge/src/shell/mod.rs` et l'option `Win32_Globalization` dans la liste des options de `windows` de `crates/t3dd_win32_bridge/Cargo.toml` (règle de partage du §14 : une ligne de rangement, une ligne d'option ajoutée par le premier lot qui l'emploie) | `win32-pont-L1` ; la validation de l'amendement 14, et D1 reprise par cette validation (17.14 ; sans le service de D1, FW17 n'aurait aucun appelant) ; l'inscription de la crate par l'agent qui conduit (DEC-086) | audit de chaque appel ; compilé sur le Mac pour les deux cibles Windows ; essais à la porte | 7 |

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
surface de `system_ui` de l'amendement 14, le paquet d'un jeu d'`application-native.md`) et ses écarts (une crate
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
`presentation.md` amendement 17 point 17.5 le dit, et les textes du système suivant `presentation.md` 17.6 (sous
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
: D1 et D2 sont portées par l'agent qui conduit à la validation de l'amendement 14, qui les reprend ou les refuse par
écrit ; D3 avec la réserve du §13.11 d'`interface-de-jeu.md` ; D4 est inscrite par l'agent qui conduit, à la
validation de cet amendement, dans le tableau des exigences pour les designs à venir de `docs/specs/A-FAIRE-DANS-L-ORDRE.md` et dans
« Ce que `application-native.md` doit établir » de `docs/specs/P7-code-de-jeu/000-presentation-du-chantier/001-chantier-code-de-jeu.md`).

