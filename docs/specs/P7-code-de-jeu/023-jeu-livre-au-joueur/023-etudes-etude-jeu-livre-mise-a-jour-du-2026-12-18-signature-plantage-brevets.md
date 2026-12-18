# Étude du jeu livré — mise à jour du 2026-12-18, partie 2/2 : signature, symboles, plantage, réglages, brevets, questions

Index : [001 spec de référence](001-etude-reference.md), section 14 · début : [022 démarrage, archives, compression, correctifs](022-etudes-etude-jeu-livre-mise-a-jour-du-2026-12-18.md).

Date : 2026-12-18. Agent : recherche (DEC-140, DEC-313, DEC-323). Mêmes marques et mêmes règles que le fichier 022 : **source**, **inférence**, **non vérifié** ; aucun chiffre n'est une mesure de notre moteur ; « l'app de référence » est Unreal, nommée seulement pour comparer.

## 1. Ce que ce fichier couvre

Signature et notarisation par plateforme (§2), symboles (§3), rapports de plantage (§4), réglages du joueur et mises à jour (§5), brevets (§6), bancs de préparation (§7), ce que les designs doivent prévoir (§8), non vérifié (§9), les cinq techniques qui battent Unreal (§10), questions pour le mainteneur (§11), sources (§12).

## 2. Signature et notarisation

### 2.1 macOS : ce que la notarisation exige

- **Source** (Apple, lue le 2026-12-18) : on ne notarise que du logiciel signé avec un certificat **Developer ID** ; un autre certificat échoue ; le **runtime durci** est obligatoire ; un **horodatage sûr** est obligatoire [S4] ; le droit de débogage (`get-task-allow`) ne doit pas rester [S3, article de blog, communauté].
- **Source** : le service accepte une image disque, un installateur plat signé ou un ZIP ; on notarise le conteneur le plus externe ; on agrafe le ticket sur le fichier distribué, sinon le système peut bloquer l'ouverture hors ligne [S4, « Packaging Mac software for distribution »].
- **Source** : la notarisation finit en 5 minutes pour la plupart des logiciels et en 15 minutes pour 98 % ; limite de **75 envois par jour** ; peu de fichiers ; pas de gros fichiers de données qui changent souvent ; toujours lire le journal, même en cas de succès [S1].
- **Source** (2026-07-13) : un fichier de plus de 4 Gio dans un ZIP fait échouer l'envoi à cause du format ZIP64 ; la parade est l'image disque [S2]. **Inférence** : un jeu de 20 Go en ZIP est donc refusé ; c'est une raison de plus de garder les données hors du paquet notarisé.
- **Source** : le service a une interface REST ; elle évite toute dépendance à macOS pour l'envoi ; l'authentification est un jeton signé (clé d'API d'App Store Connect) ; l'envoi des octets passe par Amazon S3 avec des identifiants temporaires de 12 heures [S6, doc Apple].
- **Source** : `syspolicy_check notary-submission` (macOS 14 et plus) **refait en local les contrôles du service** ; `syspolicy_check distribution` refait ceux de Gatekeeper [S3]. Une signature « ad hoc » y est notée « non adaptée à la distribution » [S3, article de blog].
- **Source** : refaire le test sur une machine neuve ou un instantané de machine virtuelle, avec fichier mis en quarantaine par un navigateur ; Gatekeeper garde des résultats en cache [S3, procédure d'Apple].

**Ce que fait l'app de référence** (001 §4.3) : identité « Apple Development » par défaut, pas de runtime durci, aucune étape de notarisation, trois lancements d'`xcodebuild`.

### 2.2 macOS : Q-8 — tester une distribution sans la signer ni l'archiver à chaque essai

Le blocage est de **temps** (5 à 15 minutes, 75 envois par jour [S1]) et de **vérité** (on teste un autre binaire que celui du joueur, défaut `LVR-F4`).

Recommandation : **un profil « test de distribution » qui compile une seule fois**, puis trois niveaux de preuve.

| Niveau | Ce qui s'exécute | Ce que cela prouve | Temps (ordre) |
|---|---|---|---|
| `test` | Compilation en configuration de livraison, symboles retirés, **signature ad hoc**, lancement du dossier | Le binaire livré démarre et joue ; aucun test de Gatekeeper | secondes |
| `controle` | Signature Developer ID avec runtime durci et horodatage, `codesign --verify --strict`, `syspolicy_check notary-submission` ; **aucun envoi** | Les mêmes contrôles que le service de notarisation, hors analyse d'Apple ; droits corrects | dizaines de secondes (**non mesuré**) |
| `production` | Niveau `controle`, puis envoi, attente, agrafage, image disque, `syspolicy_check distribution` ; test sur machine neuve avec quarantaine | Tout ce que le joueur subit | 5 à 15 minutes [S1] |

- **Un binaire, trois signatures.** On ne recompile pas entre les niveaux : seule la signature change. **Inférence** : le contenu exécutable est le même ; l'empreinte de code (cdhash) change à chaque signature.
- **Un précédent publié.** Un projet de jeu en logiciel libre signe d'abord en « ad hoc », exécute un auto-test sur le paquet, puis signe en Developer ID, notarise, agrafe, vérifie, et ne crée l'image disque qu'ensuite [S8, 2026-09-25]. Il refuse de livrer si une des cinq informations d'identification manque [S8].
- **Piège relevé.** `syspolicy_check distribution` échoue sur une application dans une image disque si le ticket est agrafé seulement à l'image [S8, article de 2026-11-11, communauté]. **Inférence** : agrafer l'application, puis l'image.
- **Comment cela bat Unreal.** Unreal n'a ni notarisation ni test local (001 §4.3, F9) et refait trois fois le projet d'outil d'Apple (F5). Nous : une compilation, une commande, trois niveaux ; progression en événements structurés (001 §16).

### 2.3 macOS : Q-11 — quel profil par défaut

| Profil | Bac à sable | Droits | Notarisation | Pour qui |
|---|---|---|---|---|
| **direct** | Non | Aucun par défaut ; chaque module ajoute le sien | Oui | Site de l'auteur, lanceurs, **Steam** |
| **direct + Steam** | Non | Deux droits du runtime durci : désactiver la validation des bibliothèques, autoriser les variables du chargeur dynamique | Oui | Steam |
| **magasin** | **Oui** | Client réseau, et le reste déclaré | Inutile (le magasin l'inclut) | Mac App Store |

**Preuves.**

- **Source** (Apple, 2026) : le bac à sable est **exigé** pour le magasin, **recommandé** hors magasin ; les services du magasin (achats intégrés, Game Center) sont indisponibles hors magasin [S5].
- **Source** : sous bac à sable, une application a besoin du droit « client réseau » pour toute connexion sortante [S5]. Le défaut d'Unreal en livraison est un bac à sable **sans** réseau (001 `LVR-F15`).
- **Source** : Steam charge sa bibliothèque et injecte son affichage par `DYLD_INSERT_LIBRARIES` ; ces bibliothèques sont signées par Valve, donc d'une autre équipe ; le runtime durci les refuse sans les deux droits ; sans eux, `SteamAPI_Init` échoue avec « code signature not valid… different Team IDs » [S8, wiki de GMEXT, lu le 2026-12-18 ; GodotSteam, 2026-08-11 ; flux Unity, communauté]. Un projet libre écrit que **Steam ne peut pas lancer ni superposer une application sous bac à sable** et fait échouer sa livraison si le droit de bac à sable est présent [S8, 2026-09-25].
- **Source** (Apple) : le droit « désactiver la validation des bibliothèques » rend Gatekeeper plus strict envers le programme ; Apple demande de n'ajouter que les droits indispensables [S4]. D'où le profil **direct + Steam** séparé : le droit n'est pas posé quand il ne sert pas.
- **Source** : les bibliothèques et greffons chargés héritent des droits de l'exécutable hôte [S4].

**Recommandation : direct par défaut ; « direct + Steam » et « magasin » nommés.** Droits posés par défaut : aucun. Chaque module déclare le sien (réseau, GPU, manettes) et la commande les assemble (EX-13 de 001).

**Point à vérifier — mods WebAssembly (DEC-203).** Le runtime durci interdit par défaut la mémoire exécutable inscriptible, sauf droit explicite [S4, doc Apple]. Un moteur WebAssembly qui compile à la volée a besoin de ce droit ; un interpréteur n'en a pas besoin (**inférence**). **Non vérifié** : le choix du moteur et son comportement sous runtime durci sur macOS. Voir la question Q-16.

**Comment cela bat Unreal.** Unreal livre un fichier de droits qui coupe le réseau (001 `LVR-F15`), n'active pas le runtime durci (`LVR-F9`) et ne sait pas notariser. Nous livrons la notarisation de bout en bout (DEC-300 point 5) avec un profil nommé par canal.

### 2.4 macOS : quel outil signe et notarise

| Outil | Licence | Remarque |
|---|---|---|
| `codesign`, `notarytool`, `stapler`, `syspolicy_check` (Apple) | Outils du système | Seule voie officielle ; exige macOS |
| Interface REST du service de notarisation | Interface publique [S6] | Permet d'envoyer depuis Linux ; on signe ailleurs |
| `apple-codesign` / `rcodesign` | **MPL-2.0** (version 0.29.0, dernière mise à jour 2024-11-29) [S7] | Signe, notarise, agrafe hors macOS ; **hors liste blanche** (DEC-061) ; son auteur conseille d'utiliser d'abord les outils d'Apple pour déboguer [S7] |

**Recommandation.** Première version : appeler les outils d'Apple sur la machine macOS, enveloppés par **notre** commande (progression en événements, annulation, étapes rejouables : EX-1 et EX-8 de 001). La signature est une étape remplaçable. Un client REST à nous (jeton ES256, envoi S3) peut venir si un jour la production se fait sur Linux. Voir Q-18.

### 2.5 Windows

- **Source** (Microsoft Learn, 2026-11-10) : le Store re-signe les paquets MSIX et ne montre aucun avertissement ; hors Store, Microsoft recommande **Azure Artifact Signing** (ex-Trusted Signing), environ 9,99 $ par mois, sans clé matérielle, intégré aux chaînes de build [S19].
- **Source** : Artifact Signing est ouvert aux **organisations** des États-Unis, du Canada, de l'Union européenne et du Royaume-Uni ; aux **particuliers** des États-Unis et du Canada seulement [S19].
- **Source** : le certificat EV n'évite plus l'avertissement SmartScreen depuis 2024 ; la réputation se construit avec la durée et le volume de téléchargements, avec une identité de signature constante ; il n'existe ni procédure ni besoin de soumettre un fichier pour la réputation côté grand public [S19, 2026-05-06].
- **Source** : les certificats vendus par une autorité sont limités à **460 jours** depuis le 2026-03-01 ; la clé doit être dans un module matériel depuis le 2023-06-01 [S19, 2026-07-21 et 2026-01-14].
- **Source** : les certificats d'Artifact Signing sont renouvelés chaque jour et ne valent que **72 heures** [S19, Microsoft Learn, 2026-11-24] (un article de presse dit 24 heures : **écart non résolu**). L'**horodatage** est donc indispensable ; point d'horodatage de Microsoft : `timestamp.acs.microsoft.com` [S19].
- **Inférence** : signer **tous** les fichiers exécutables (jeu, lanceur, bibliothèques) avec la même identité ; ne rien modifier après la signature [S19 : « ne pas modifier les fichiers signés »].
- **Non vérifié** : MSIX pour un jeu hors du Store (lecture seule du dossier d'installation, démarrage), Xbox et autres consoles.
- **Ce que fait l'app de référence** (001 §4.6) : signature seulement sur demande, certificat cherché par nom dans le magasin de la machine, serveurs d'horodatage figés dans le code.

**Recommandation.** Livrer un **dossier de fichiers ordinaires** (Steam, zip) ; signer chaque exécutable par l'outil de signature de Microsoft avec l'identité de l'éditeur et un horodatage ; l'identité reste la même d'une version à l'autre. Le choix du service dépend du titulaire (Q-15).

### 2.6 Linux

- **Source** (Valve, 2024-12-12) : la version livrée sur Steam doit être un dossier de fichiers ordinaires, sans AppImage ni autre emballage ; le conteneur de Steam donne la portabilité ; compiler dans le SDK de Steam Runtime [S20].
- **Source** (Valve, README) : **Steam Linux Runtime 4.0** (conteneur Debian 13, sorti en 2025) est l'environnement recommandé pour les nouveaux jeux natifs ; la version 3.0 « sniper » (Debian 11) reste prise en charge ; les images du SDK sont publiées au format OCI [S20].
- **Source** : AppImage « n'est pas toujours aussi portable qu'il le promet » et entre en conflit avec les conteneurs ; hors Steam, on peut livrer une version distincte [S20].
- **Source** : le conteneur de Steam exige des espaces de noms utilisateur non privilégiés (comme Flatpak) [S20].
- **Non vérifié** : Flatpak comme canal de jeu (accès GPU, manettes) ; aucune signature obligatoire sous Linux.

**Recommandation.** Compiler dans l'image du SDK de Steam Runtime 4 ; livrer un dossier ; ajouter une archive `tar.zst` et une signature détachée de notre racine d'index (Ed25519, 017 §3.14) pour le canal direct. Flatpak : à étudier.

### 2.7 Consoles

Aucune règle publique lue, sauf le format de paquet Xbox PC (022 §6.1). **Non vérifié** pour PlayStation, Switch ; sources sous accord de confidentialité (hors recherche publique).

## 3. Symboles

- **Source** (Cargo) : `strip = "symbols"` retire les symboles ; `"debuginfo"` retire les informations de débogage seules ; la valeur par défaut est « rien » ; `split-debuginfo` vaut « unpacked » par défaut sur macOS quand le profil produit du débogage [S28, doc Cargo lue le 2026-12-18]. **Conséquence** : un profil de livraison de Rust ne retire rien sans réglage. Le défaut `LVR-F1` de 001 (Mac : informations retirées, noms gardés) se corrige en demandant le retrait total des symboles, comme sous Linux.
- **Inférence** : le profil de livraison fixe `strip = "symbols"`, conserve un fichier de symboles séparé par version, et **un test** (EX-3 de 001) cherche dans l'exécutable livré les préfixes de chemins de la machine de build et les noms de fonctions du moteur.
- **Non vérifié** : le réglage de rustc qui remplace le préfixe des chemins de source (je ne l'ai pas relu) ; l'identifiant de construction (build-id) que rustc écrit par défaut sous chaque système.
- **Dossier par version** (DEC-300 point 7) : dSYM sous macOS, PDB sous Windows, fichier de débogage sous Linux, un dossier `symboles/<version>-<identifiant>/` gardé par l'auteur ; jamais dans le jeu livré.

## 4. Rapports de plantage (Q-10)

### 4.1 Les briques ouvertes, en Rust

| Brique | Rôle | Licence | Version et date (crates.io) | Limites publiées |
|---|---|---|---|---|
| `crash-handler` | Appelle notre code au plantage ; signaux sous Linux, exceptions sous Windows, ports d'exception sous macOS | MIT OU Apache-2.0 | 0.8.1, mise à jour 2026-09-25 | — [S21] |
| `crash-context` | Types portables du contexte du plantage | MIT | 0.8.1, 2026-12-10 | — [S21] |
| `minidump-writer` | Écrit un minidump d'un processus **externe** | MIT | 0.15.0, 2026-12-17 | ✅ x86-64 Windows, Linux, macOS ; ✅ aarch64 macOS ; ⚠️ aarch64 Linux : « non testé » ; ⭕ aarch64 Windows : **non écrit** [S21] |
| `minidumper` | Client et serveur de communication pour écrire le dump hors du processus qui plante | Apache-2.0 (dépôt d'Embark ; double licence MIT sur chaque crate) | — | — [S21] |
| Crashpad (C++, Google) | Gestionnaire et envoi | Apache-2.0 | — | Ne démarre pas sous bac à sable [S21, Sentry, 2026-07-01] |
| SDK Sentry pour Rust | Envoi vers Sentry | **non vérifié** | 0.49.6 | Lance un second processus avec **notre binaire** [S21, 2026-11-18] |
| Serveur Sentry | Réception, analyse | **FSL-1.1-Apache-2.0** (licence « source disponible », pas ouverte) | — | Hors liste blanche [S21] |

- **Source** : écrire un dump depuis le processus qui plante est « par nature peu fiable » ; la voie conseillée est un processus externe [S21, README de `minidump-writer`]. Crashpad et le SDK de Sentry font de même [S21].
- **Source** : `minidump-writer` sait **nettoyer la pile** (remplacer les valeurs qui ne sont pas des pointeurs) avant l'écriture [S21].
- **Inférence — lacune de couverture.** Windows sur ARM64 n'a pas d'écrivain dans `minidump-writer` ; Linux sur ARM64 est « non testé ». DEC-148 veut l'égalité des plateformes : il faut une voie pour ces deux cas (Q-17).
- **Format.** Le minidump est le format de Breakpad, lisible par plusieurs serveurs ouverts ou non. Notre moteur **n'impose aucun serveur** : il écrit un minidump et un rapport en texte ; un adaptateur optionnel envoie vers l'adresse que l'auteur règle. **Inférence.**

### 4.2 Ce que contient un minidump, et ce que cela change

- **Source** (Sentry, 2026-11-18) : un minidump est un instantané de mémoire ; il peut contenir des variables d'environnement, des chemins locaux, des champs de saisie, des mots de passe [S21].
- **Source** (Mozilla) : les dumps contiennent de la mémoire du tas qui « peut contenir des secrets », réservés à peu de personnes [S22, Crash Stats]. Un utilisateur a trouvé des cookies d'authentification dans un dump en attente et a jugé la boîte de dialogue trompeuse ; Mozilla a reconnu l'écart avec son principe « pas de surprise » [S22, bogue 1733573].
- **Source** : Mozilla ne peut pas envoyer les données **automatiquement par défaut** parce qu'elle ne sait pas exactement ce que le dump a saisi [S22, bogue 1177121].

### 4.3 Qui envoie, et avec quel accord

| Politique | Pour | Contre |
|---|---|---|
| **Aucun envoi** | Vie privée maximale | L'auteur ne voit pas les plantages |
| **Envoi automatique** (retrait possible) | Beaucoup de rapports | Le RGPD dit que le silence ou une case précochée **ne vaut pas accord** (considérant 32) ; retirer l'accord doit être aussi simple que le donner (article 7) [S22] |
| **Demande à chaque plantage**, avec choix « toujours » | Accord clair ; aucun envoi secret ; c'est ce que fait Mozilla : demande à chaque fois sauf si le joueur active l'envoi automatique, **défaut : pas d'envoi automatique** [S22, 2025-06-26] | Moins de rapports |

**Source** : Mozilla sépare un **ping de plantage** (sous-ensemble sans donnée personnelle, sans dump, en collecte par défaut comme la télémétrie) du **rapport** (avec dump) qui demande un accord [S22, doc de Firefox]. **Inférence** : notre moteur n'a aucune télémétrie par défaut ; aucun ping non plus sans accord.

**Recommandation pour Q-10.**

1. Le rapport local est **toujours** écrit : minidump réduit (pile nettoyée), plus un fichier texte lisible (version, plateforme, identifiants de modules, trames en « module + décalage », message de panique, dernier extrait du journal). Le dossier personnel de l'utilisateur est remplacé par `~` avant l'écriture (**inférence**, pour retirer le nom de compte des chemins).
2. L'envoi est un processus **à part** (le binaire du jeu lancé en mode rapport, comme le SDK de Sentry [S21]) ; le jeu qui a planté n'ouvre aucune connexion.
3. Au lancement qui suit, une fenêtre dit ce que contient le rapport (liste des fichiers, taille, résumé) et propose : **Envoyer cette fois**, **Toujours envoyer**, **Ne pas envoyer** (défaut). Retirer « toujours » se fait dans les réglages.
4. **Aucune adresse par défaut** (comme Unreal) ; l'auteur règle l'adresse (réglage de projet). Sans adresse, la fenêtre ne s'affiche pas.
5. L'adaptateur d'envoi n'impose pas Sentry : un format de dump ouvert et une adresse suffisent. Le serveur Sentry est sous licence « source disponible » [S21] : nous ne bâtissons rien dessus.

**Comment cela bat Unreal.** Unreal n'écrit rien en version de titulaire de licence quand le plantage est « sans surveillance », sans client de rapport par défaut, et n'a pas de politique d'accord (001 §6, `LVR-F12`). Nous écrivons toujours un rapport lisible, nous demandons un accord clair, et nous n'imposons aucun serveur.

**Non vérifié :** le comportement du re-lancement du binaire sous bac à sable (profil magasin) ; Crashpad n'y démarre pas [S21].

## 5. Réglages du joueur (Q-12) et mises à jour de l'application

### 5.1 Q-12 — le fichier de réglages du joueur

**Ce qui se passe chez Unreal** (forums publics d'Epic, pas du code) : des auteurs de jeux demandent comment empêcher les joueurs de changer des variables de rendu par un fichier texte d'un jeu livré ; l'un d'eux écrit que le même fichier permet d'injecter des valeurs qui cassent le rendu et ouvrent des triches en ligne [S23, 2021-09-28 et 2023-12-10]. Je n'ai lu aucune réponse officielle d'Epic dans ces fils. L'API publique du moteur a un indicateur « triche » dont le comportement diffère en version finale [S23, doc 5.5]. Un fichier en clair posé dans le dossier de l'utilisateur l'emporte sur les valeurs des archives, chiffrées ou non [S23, 2023-12-07]. Des réglages de build existent pour que le moteur ne lise plus de fichier hors des archives [S23, 2025-01-07].

**Source** : un auteur résume : tout changement côté client reste possible ; un jeu en réseau a besoin d'une validation côté serveur [S23, 2023-12-07].

**Recommandation : liste blanche.**

- Chaque réglage déclare `player_editable` (faux par défaut), un type, une borne ou une liste de valeurs.
- Le fichier JSON (DEC-127) est lu au démarrage par un lecteur du moteur : une clé inconnue ou non modifiable est **ignorée avec une ligne de journal visible** (jamais en silence) ; une valeur hors borne est ramenée à la borne et signalée.
- Aucun réglage de la classe « triche » ou « équité en ligne » n'est modifiable ; en réseau, le serveur reste l'autorité (renvoi : spec réseau).
- Le coût d'un petit fichier est négligeable (**inférence**).

**Comment cela bat Unreal.** Chez lui, tout réglage non marqué « triche » est lu (001 `LVR-F14`). Chez nous, tout réglage non déclaré modifiable est refusé (EX-5 de 001).

### 5.2 Mettre à jour l'application elle-même (canal direct)

- **Source** : Velopack (MIT, écrit en Rust, version 1.2.161 stable) crée un installateur, des mises à jour et des paquets delta ; il enchaîne au plus 10 deltas avant de retomber sur le paquet complet et vérifie des sommes SHA-256 [S24].
- **Source** : le cadre de mise à jour TUF (spécification 1.0.37, 2026-10-08) décrit l'attaque par **retour en arrière** et l'attaque par **numéro de version trop haut**, avec des rôles racine, cibles, instantané, horodatage [S24]. La crate Rust `tuf` est en **bêta**, « API instable, pas prête pour la production » [S24].
- **Inférence** : notre racine d'index signée (Ed25519, 017 §3.14) reprend deux idées de TUF : un **numéro de version qui ne décroît jamais** (refus du retour en arrière) et une **date d'expiration** ; nous n'ajoutons aucune dépendance.
- **Non vérifié** : Sparkle (macOS) ; ses licences et son accord avec le runtime durci n'ont pas été relus.
- **Recommandation** : l'exécutable se met à jour par `zstd --patch-from` (022 §6.2) avec repli sur le fichier complet ; les données par la voie V2 (022 §6.4). Sur Steam, Epic, Xbox : les boutiques s'en chargent.

## 6. Brevets : revendication 1 lue

**Règle** (DEC-332) : jamais une technique brevetée ; une autre voie. **Limite** : je lis la revendication 1 de chaque brevet (texte de l'office américain, lu le 2026-12-18). Ce n'est **pas un avis juridique**. Tous sont américains ; la famille, la date de priorité et la validité n'ont pas été vérifiées. Le conseil en brevets doit confirmer (DEC-214).

| Brevet | Titulaire, octroi | Revendication 1, en bref | Touche | Notre autre voie |
|---|---|---|---|---|
| US 11,157,472 B1 | Valve, 2021-10-26 | Un serveur génère un manifeste de décalages d'octets : une partie de la version 1 contenue dans la version 2 et une partie de la version 2 absente de la version 1 ; il envoie le manifeste et la partie neuve à un client qui possède la partie ancienne [S26] | Voie V3 (022 §6.4) | V2 : une partie neuve complète, aucun manifeste de décalages entre deux versions d'un même fichier |
| US 11,709,810 B1 | Valve, 2023-07-25 | Le client reçoit un morceau neuf **sans** recevoir un morceau commun, reçoit des **décalages**, et **recompose** le fichier de la version 2 avec le morceau neuf, le morceau ancien pris dans la version 1 et les décalages [S26] | V3 ; la mise à jour de fichier en place | V2 : le client ne recompose jamais un fichier à partir de morceaux anciens et neufs |
| US 11,886,391 B2 | Valve, 2024-01-30 | Le serveur repère dans une version des **valeurs qui sont des décalages vers le même fichier**, délimite des portions autour d'elles, et en déduit des portions à comparer [S26] | Le découpage conscient des pointeurs | Notre index est séparé des données et relatif : il n'y a pas de pointeur à repérer |
| US 12,443,570 B2 | Valve, 2025-10-14 | Même famille : première et seconde valeurs pointant vers des lieux du fichier ; données d'identification de la portion intermédiaire ; mise à jour du fichier chez le client sans envoyer la version entière [S26] | idem | idem |
| US 11,070,618 B2 | Valve, 2021-07-20 | Compression par **dictionnaires** générés pour des portions de deux versions, dictionnaire dérivé du premier, différence comparée à un seuil, stockage d'un dictionnaire ou d'une référence comme fichier de correctif [S26] | Correctif binaire à dictionnaires | `zstd --patch-from` utilise l'ancien fichier entier comme dictionnaire [S15] : **inférence** : ne reprend pas cette suite d'étapes ; le conseil confirme |
| US 12,169,706 B2 | Sony Interactive Entertainment, 2024-12-17 | Concaténer des données en un jeu continu, le **diviser en morceaux de taille variable**, **compresser chaque morceau**, le diviser en blocs fixes, **chiffrer** les blocs, stocker ou envoyer [S26] | Découpage par contenu + compression par morceau + chiffrement (modèle de Steam et de Riot) | Nos unités sont des **assets** (étendues), pas des morceaux de taille variable d'un flux concaténé ; aucun chiffrement par défaut (DEC-300 : signature) |
| US 2024/0082706 A1 | Activision, demande publiée 2024-03-14 | Titre : gestion et distribution de contenu pour le développement de jeux ; **revendications non lues** | Inconnu | **Non vérifié** |
| US 11,234,023 B2 | Microsoft, 2022-01-25 | Un système avec un **décodeur rANS** à structure **en deux phases** (mise à jour sélective de l'état, puis fusion sélective de données, puis génération de symbole) [S25] | Les codeurs de la famille ANS | zstd code ses séquences avec **FSE (tANS)** et Huffman, pas un décodeur rANS à deux phases [S25, rapport de Duda ; S16] : **inférence** : non concerné ; ne pas écrire de décodeur rANS à deux phases |

**Contexte de ce dernier brevet.** Google a abandonné sa demande liée à ANS en 2018 [S25, The Register, 2022-02-17] ; Microsoft a obtenu son brevet en 2022 malgré deux refus de l'office en 2020 [S25] ; un avis demandé par l'université de l'inventeur d'ANS juge sa portée limitée à une mise en œuvre précise [S25, lettre du ministère polonais, 2022-12-05]. Le brevet est « actif » [S25, Google Patents].

**Brevets ajoutés par 024 §5 :** US 12,003,580 (Valve), US 11,307,841 (Sony), US 10,360,017 (Microsoft). Ils s'ajoutent à la liste de Q-14.

**Ce que la lecture change pour nos choix.**

1. Voie V2 recommandée pour notre canal ; V3 **interdite** avant la lecture par le conseil.
2. Aucun découpage par contenu d'un flux concaténé suivi d'une compression par morceau et d'un chiffrement par bloc.
3. Aucun réassemblage de fichier avec décalages à partir d'anciens et de nouveaux morceaux.
4. Les boutiques (Steam, Epic, Xbox) font leur propre delta : leurs brevets ne sont pas les nôtres pour la livraison de fichiers ordinaires.
5. **Non vérifié** : les brevets de DEC-214 (US 2024/0335746, US 10,987,579) restent à lire ; le cache d'installation par empreintes de 017 §3.40 doit être relu avec les cinq brevets de Valve.

## 7. Bancs de préparation (machine de mesure du moment : M2 Max ; seuls les bancs macOS tournent)

| Banc | Ce qu'il mesure | Décide |
|---|---|---|
| `prep-demarrage-premier-lancement` | Temps entre l'ouverture et la première image d'une application **téléchargée** (mise en quarantaine), sur machine neuve ou instantané de machine virtuelle ; taille du paquet 0,1 / 1 / 20 Go ; données dans le paquet et hors du paquet ; avec et sans agrafage | Données hors du paquet (profil direct) ; budget de démarrage |
| `prep-montage-index` | Montage de 1 000, 100 000 et 1 million de fichiers, 1, 20 et 200 parties ; index global contre racine + parties ; mémoire ; fils | Q-7 |
| `prep-index-hachage-parfait` | `ptr_hash` contre table de hachage ordinaire, contre tri et recherche par bissection ; octets par entrée ; ns par recherche ; temps de construction ; dépendances et licences | §4.3 de 022 |
| `prep-compression-niveau` | zstd niveaux 3, 10, 19, 22 sur du contenu cuit : taille, vitesse de décodage sur 1 à N cœurs, étendues « démarrage » brutes ou LZ4 ; temps jusqu'à la première image | Q-6 |
| `prep-delta-livraison` | Deux versions réelles d'un jeu d'essai ; octets à télécharger pour 1 asset changé, 1 % des assets, un réordonnancement ; voies V1, V2, grille fixe de 1 Mio (modèle de boutique), découpage par contenu **sur nos parties** ; espace mort de V2 ; coût du « rebase » | Q-13 |
| `prep-signature-mac` | Durée de chaque étape (signature, contrôle local, envoi, attente, agrafage, image disque) ; ZIP contre image ; effet de la taille du paquet | Q-8 |
| `prep-plantage-minidump` | Taille et durée d'écriture d'un minidump réduit ; Windows ARM64 et Linux ARM64 ; sous bac à sable (profil magasin) | Q-10, Q-17 |
| `prep-binaire-sans-trace` | Nombre de chemins de la machine de build et de noms de fonctions dans l'exécutable livré (EX-3 de 001) | Réglage de strip |
| `prep-reglages-joueur` | Fichier JSON piégé : clés inconnues, valeurs hors borne, très gros fichier, clés doublées | Q-12 |

## 8. Ce que les designs doivent prévoir

| Design ou spec | À prévoir |
|---|---|
| `P4-…/017-…/010-…` §3.7, §3.14 | L'index de partie est un fichier séparé des données ; la racine est signée et porte un numéro de version croissant et une expiration |
| `P4-…/018-…` (format des paquets, cuisson) | Index séparé et relatif ; ordre stable des assets ; codeur zstd épinglé ; table « contenu + paramètres + version du codeur → octets » ; classe d'étendue « démarrage » ; partie de correctif à priorité explicite ; « rebase » |
| `P4-…/017-…/013-…` (téléchargement) | La voie V2 passe avant V3 ; relire §3.40 avec les brevets du §6 |
| `modules-et-build` | Profils de livraison : `test`, `controle`, `production` ; profils Mac : direct, direct + Steam, magasin ; droits déclarés par module |
| `shaders-et-pipelines` | Cache de pipelines livré : renvoi seulement |
| Réglages (DEC-127) | `player_editable`, bornes ; `delivery.*` ; adresse de rapport vide |
| Pilotage (règle n°3) | Commandes `package`, `sign`, `notarize`, `crash.symbolicate`, `settings.player.validate` ; progression en événements |

## 9. Ce qui n'est pas vérifié

- **Temps réels** : vérification de Gatekeeper d'un gros paquet sur le Mac de mesure ; durée du contrôle local de la notarisation ; aucun chiffre pour le M2 Max.
- **Algorithme exact de Steam** : le texte de Valve dit « environ 1 Mo » et dit qu'un mélange des assets n'est pas détecté ; un blog parle d'un découpage par contenu ; non tranché.
- **Riot** : le chiffre des 5 000 paquets vient d'une source secondaire.
- **Consoles** : PlayStation et Switch.
- **Licences** : xdelta3, bsdiff (non relues) ; dépendances de `ptr_hash` ; licence de l'image du SDK de Steam Runtime ; licence de `minidumper` (dépôt d'Embark sous Apache-2.0 d'après la page, crates sous MIT ou Apache).
- **Brevets** : famille et priorité des brevets de Valve ; couverture hors États-Unis ; revendications de la demande d'Activision ; les deux brevets de DEC-214.
- **Wasm sous runtime durci** : moteur et comportement.
- **Sparkle**, **Flatpak** (jeux), **MSIX** hors Store, **réglage de rustc pour le préfixe des chemins**, identifiant de construction par défaut.
- **Windows** : écart de 24 heures contre 72 heures sur la durée des certificats d'Artifact Signing.
- **Budget web** : environ 24 recherches et 6 lectures directes ; la taille du contexte de la session a arrêté la recherche avant le quota de 90.

## 10. Les cinq techniques qui battent Unreal sur ce sujet

| N° | Technique | Unreal (001) | Gain attendu (source) |
|---|---|---|---|
| **J1** | Index racine minuscule + index par partie séparé des données, hachage parfait minimal | Deux index complets par archive, montage séquentiel | Montage proportionnel aux parties utilisées ; correctif local [S11, S18] ; banc `prep-montage-index` |
| **J2** | zstd niveau 19 par étendue ; classe « démarrage » brute ou LZ4 ; codeur épinglé ; octets réutilisés | Niveau 7 ; blocs de 64 Kio ; codec fermé | Fichiers plus petits à décodage égal [S16, S17] ; premier affichage plus tôt (à mesurer) |
| **J3** | Correctifs additifs par étendue, priorité explicite, « rebase » rare ; livraison de fichiers ordinaires aux boutiques ; pas de remplissage à 1 Mio | Archive de correctif par le nom ; paquets entiers ; remplissage conseillé [S11, S12] | Correctifs de l'ordre des assets changés (inférence ×10 sur de petits assets) ; sans brevet connu (§6) |
| **J4** | Production Mac en une commande : Developer ID, runtime durci, notarisation, agrafage, contrôle local sans envoi ; profil direct par défaut ; données hors du paquet | Trois `xcodebuild`, aucune notarisation, bac à sable sans réseau | Moins d'étapes ; pas de dépendance au projet d'Xcode ; paquet vérifié plus vite (à mesurer) [S1, S3, S5, S9] |
| **J5** | Rapport de plantage hors processus, minidump réduit, accord clair, adresse vide, symboles par version, rapport lisible sur place | Rien d'écrit pour un plantage sans surveillance en version de titulaire de licence ; client absent | Vie privée prouvée (RGPD, Mozilla) ; rapport toujours lisible [S21, S22] |

## 11. Questions pour le mainteneur

Format : **Q — question simple ; A (recommandé) : … — gain, source ; B : …**

- **Q-13 — Comment livrer un correctif sur notre propre canal ?** A (recommandé) : **parties de correctif additives** par étendue, à priorité explicite, avec « rebase » rare ; les boutiques reçoivent des fichiers ordinaires — correctifs de l'ordre des assets changés (inférence ×10), sans brevet connu (§6), source S11, S12. B : remplacement de partie entière — plus simple, correctif gros. C : morceaux et réassemblage — le plus fin, **interdit** avant la lecture des brevets (DEC-332).
- **Q-14 — Quels brevets le conseil lit-il avant le design de la livraison ?** A (recommandé) : ajouter à la liste de DEC-214 les sept brevets de livraison du §6 (cinq de Valve, un de Sony, la demande d'Activision) ; sans eux le cache d'installation de 017 §3.40 reste « à relire ». B : seulement ceux de V3.
- **Q-15 — Qui est le titulaire de la signature Windows ?** A (recommandé) : une **organisation** de l'Union européenne ou du Royaume-Uni avec **Azure Artifact Signing** — environ 9,99 $ par mois, sans clé matérielle [S19]. B : un certificat OV d'une autorité (150 à 300 $ par an, module matériel obligatoire, 460 jours au plus) — seul choix si le titulaire est un **particulier** hors États-Unis et Canada [S19].
- **Q-16 — Les mods WebAssembly peuvent-ils exiger le droit de mémoire exécutable sur macOS ?** A (recommandé) : non ; interpréteur par défaut, aucun droit de compilation à la volée ; compilation à la volée seulement si l'auteur l'active et assume le droit — profil de droits minimal, Gatekeeper plus strict seulement quand c'est demandé [S4]. B : compilation à la volée par défaut avec le droit — plus rapide, **non mesuré**.
- **Q-17 — Comment couvrir Windows et Linux sur ARM64 pour le minidump ?** A (recommandé) : `minidump-writer` pour macOS, Linux x86-64 et Windows x86-64 ; **l'API du système** dans une petite crate-frontière pour Windows ARM64 ; banc d'abord pour Linux ARM64 — couverture égale (DEC-148), source S21. B : attendre que la crate couvre ces cibles.
- **Q-18 — Quel outil signe et notarise sur Mac ?** A (recommandé) : les **outils d'Apple** enveloppés par notre commande (macOS requis) — voie officielle, sans licence à admettre [S3, S4]. B : un client REST à nous si la production passe un jour par Linux [S6]. C : `rcodesign` (MPL-2.0) comme outil externe de CI, hors dépendances — **à ta décision** (DEC-061).
- **Q-19 — Sur Mac, le profil direct pose-t-il les données hors de l'application ?** A (recommandé) : oui, l'application reste légère ; les parties vivent dans le dossier du jeu ou dans les données de l'utilisateur — vérification du système et notarisation proportionnelles à l'exécutable [S1, S9 ; à mesurer]. B : tout dans le paquet comme le magasin l'attend.

## 12. Sources

Pages lues le 2026-12-18 ; la date de chaque source est celle qu'elle porte.

- [S1] Apple, « Customizing the notarization workflow » (limites, durées, conteneurs, agrafage).
- [S2] Wade Tregaskis, « Apple's notarytool can't handle ZIP64 files », 2026-07-13 ; M. Tsai, 2026-07-23.
- [S3] Apple, page de manuel `syspolicy_check`, 2023-02-07 ; Apple Developer Forums, « Resolving Trusted Execution Problems », 2025-08-06, et « Testing a Notarised Product », 2020-03-25 ; issoh.co.jp, 2025-05-22 (macOS 26).
- [S4] Apple, « Resolving common notarization issues », « Packaging Mac software for distribution », « Hardened Runtime », « Configuring the hardened runtime », « Notarizing macOS software before distribution », droits « Disable Library Validation » et « Allow DYLD environment variables ».
- [S5] Apple, « Distributing software on macOS » (tableau magasin et hors magasin, 2026) ; « Configuring the macOS App Sandbox » ; droit `network.client`.
- [S6] Apple, « Submitting software for notarization over the web » et « Notary API ».
- [S7] crates.io, `apple-codesign` 0.29.0 (MPL-2.0) ; documentation de `rcodesign` ; G. Szorc, 2022-08-08.
- [S8] Projet « Standard of Iron », article sur la signature et la notarisation, 2026-09-25 (communauté) ; wiki YoYo GMEXT-Steamworks ; GodotSteam, 2026-08-11 ; flux Unity de distribution Apple (communauté) ; Amore, 2026-11-11 (communauté).
- [S9] Eclectic Light Company, 2025-04-22 et 2025-09-28 ; safetoquit.com, 2026-11-09 (communauté) ; issue GitHub LNPANDY/NX2Apple, 2026-11-09 (communauté).
- [S10] Apple, « Reducing your app's launch time » ; WWDC22, « Link fast: Improve build and launch times » ; WWDC19, « Optimizing App Launch ».
- [S11] Valve, Steamworks, « Uploading to Steam » (texte lu directement) ; GameNewsLine, 2026-11-06 et 2026-11-17 (articles de seconde main).
- [S12] Epic, documentation de BuildPatch Tool (versions 1.5 à 1.8.8) et API de chunks ; forum d'Epic, « Question about PAK files, chunking », 2025-05-27.
- [S13] Microsoft, « Measure PC content updates », GDK d'octobre 2026.
- [S14] Riot Games Technology, « Supercharging Data Delivery: The New League Patcher », 2019-07-30 ; syntaqx.com (source secondaire).
- [S15] sisong/HDiffPatch (README) ; facebook/zstd, version 1.4.5 (2020-05-22) et wiki « Zstandard as a patching engine » ; `presage` ; divvun/bidiff.
- [S16] facebook/zstd, README (licence BSD ou GPLv2 ; banc i7-9700K) et en-tête public de la bibliothèque (texte sur le déterminisme).
- [S17] Godot, « Exporting packs, patches, and mods ».
- [S18] crates.io `ptr_hash` 2.1.5 (MIT) ; `pthash` 0.4.0 (GPL-3.0-or-later) ; PTHash (SIGIR 2021) ; PtrHash (SEA 2025).
- [S19] Microsoft Learn : « Code signing options for Windows app developers » (2026-11-10), « SmartScreen reputation » (2026-05-06), « Artifact Signing certificate management » (2026-11-24) ; Azure, page produit ; devclass.com, 2026-01-14 ; my-ssl.com, 2026-07-21 ; DigiCert, 2026-06-02.
- [S20] ValveSoftware/steam-runtime (README, `doc/goals.md`, notes connues) ; issue 723 (smcv, 2024-12-12).
- [S21] EmbarkStudios/crash-handling ; crates.io `crash-handler`, `crash-context`, `minidump-writer` ; Sentry, « Native Crash Reporting for Rust » (2026-11-18) et « Crashpad » (2026-07-01) ; getsentry/sentry `LICENSE.md` (FSL-1.1-Apache-2.0) ; chromium/crashpad (Apache-2.0).
- [S22] Mozilla : avis de confidentialité de Firefox (2026-05-04) ; documentation du client de rapport ; Crash Stats « Protected Data Access » ; Firefox pour Android (2025-06-26) ; bogues 1733573 et 1177121 ; règlement (UE) 2016/679, considérants 32 et 42, articles 4, 6, 7 (EUR-Lex).
- [S23] Forums d'Epic : 2021-09-28 ; 2023-12-10 ; 2020-06-25 (fil à réponses jusqu'en 2025-01-07) ; documentation de l'API publique des indicateurs de variables de console, version 5.5.
- [S24] crates.io `velopack` ; docs.rs `velopack` ; theupdateframework/rust-tuf ; spécification de TUF 1.0.37, 2026-10-08.
- [S25] USPTO, US 11,234,023 ; Google Patents ; The Register, 2021-03-13 et 2022-02-17 ; J. Duda, « Entropy coding at planetary scale », v4.2 ; lettre du ministère polonais, 2022-12-05.
- [S26] USPTO : US 11,157,472 ; US 11,709,810 ; US 11,886,391 ; US 12,443,570 ; US 11,070,618 ; US 12,169,706 ; demande US 2024/0082706.
- [S27] ValveSoftware/Fossilize (MIT) ; GamingOnLinux, 2020-05-26 ; Phoronix, 2020-05-30.
- [S28] The Cargo Book, « Profiles » (`strip`, `split-debuginfo`).
- [S29] Études voisines du dépôt : `P4-…/017-…/005-…`, `006-…` ; `018-…/003-…`, `007-…` ; spec `001-etude-reference.md` de ce dossier.
