# presentation — amendement 17, suite 3
Index : [presentation.md](011-presentation-sommaire-et-validation.md) · [amendements](../../P2/011-presentation-et-latence/README.md)

**D1. À `presentation.md` amendement 14 (le module `system_ui`), à sa validation : le service de la langue des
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
Non, Annuler), dans les langues du processus (amendement 17, 17.6) ».

**D2. À `core.md` (amendement 25, point 177), à `reglages.md` (§3.6) et au module `window` de ce design : la langue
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
amendement 22 point 1), et son nom dans `fact_names` ; jamais dans la famille `platform.a11y.*`, dont le fournisseur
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
libellés du système (Oui, Non, Annuler), dans les langues du processus (`presentation.md` amendement 17, 17.6) » ;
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
(17.8) ; (9) `-AppleLanguages` et le manuel (17.10, 17.14) ; (10) qui valide quoi, et l'attente de l'amendement 14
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
`win32-pont-langue` attend aussi D1 reprise par la validation de l'amendement 14 (17.10) ; chaque morceau de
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

**Question 20 (amendement 17 ; répondue le 2026-12-03 : option 3, la réponse sous les options ; le texte de la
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

**Question 21 (amendement 17, 17.16 ; répondue le 2026-12-03 : option 1, la réponse sous les options ; le texte de la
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

**Question 23 (amendement 17, 17.16 ; répondue le 2026-12-03 : option 1, la réponse sous les options ; le texte de la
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

