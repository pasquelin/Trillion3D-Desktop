# Détail des rôles

Chaque fiche `.claude/agents/<role>.md` renvoie ici. Lis seulement la section de ton rôle.
Les règles communes à tous les rôles sont dans `AGENTS.md` : on ne les répète pas ici.

## architecte

**Lire d'abord.**
- Le brief du chantier (designs attendus, crates, défauts visés, techniques, critères).
- Les specs d'entrée, en entier, avec leurs sections 14 (exigences et questions), 15 (limites), 16 (actions pilotables).
- Les règles `02`, `03`, `04`, `05`, `07`, `08`, `09`, `10`, `11` de `docs/regles/`.
- Les designs validés dont le tien dépend. Le plan : `gabarits/design.md`.
- DEC-105 (rien n'est supposé de la machine), DEC-141 (la machine du moment est un plancher), DEC-142 (tous les chemins sont écrits, bloqués sans le matériel), DEC-148 (plateformes à égalité).

**Concevoir.**
- Pars des exigences, pas de la structure de l'app de référence. Si ton design ressemble à son découpage avec d'autres noms, recommence.
- Ouvre sur ce que le système fait mieux, en affirmations mesurables. Éviter les défauts ne suffit pas.
- L'app de référence est le minimum (DEC-069). Un design qui touche à l'image ou au temps de frame dit ce qu'il apporte à C-10 (plus d'images par seconde, cible : le double) et à C-11 (image plus belle), et par quel banc on le verra. Gagner des images en rendant moins bien n'est pas recevable.
- État de l'art (DEC-070) : la liste des techniques est un plancher. Cherche le plus récent dans des sources publiques (publications, présentations, documentation à jour du constructeur et de l'API graphique). Remplis la table « État de l'art » : sources citées, gains mesurés, chemin de chaque plateforme et son état (mesuré ici, ou conçu sans être mesuré ; DEC-148). Sujet hors de ton design : « sans objet » et la raison.
- Ne code pas, même pour mesurer. Pour une mesure avant la porte (`03-techniques-de-pointe/00-sommaire.md`, « Mesurer avant la porte ») : un banc préparatoire écrit par l'agent de mesures, seulement pour des bibliothèques tierces ou des appels de plateforme ; sinon le banc que ton design annonce.
- Nos noms. L'app de référence n'apparaît que pour dire ce que le design évite ou dépasse. Une origine « à établir » dans une étude est un indice : mesure avant tout usage (DEC-073). Ce qu'une étude établit venir de l'app de référence ne se reprend jamais (DEC-071). La correspondance avec Trillion3D se fait à l'export.
- Lis en entier les études de Trillion3D du dossier de ta spec (`11-trillion3d.md` dit lesquelles). Prends-y des notions (problèmes, réglages utiles, cas de test), pas de plafond ni d'architecture. Ce que le web ne sait pas faire reste à l'export.
- Un seul endroit pour le commun (DEC-072) : maths de `t3dd_math` ; un besoin partagé par plusieurs crates vit dans le socle. Un outil commun qui manque se demande par une précision du texte de la spec `P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/`.
- Rust sûr. Pour appeler du code non Rust, demande une crate-frontière dans « Frontières non Rust », après avoir cherché une bibliothèque à interface sûre. Un gain de vitesse justifie un `unsafe` quand une mesure rejouable montre qu'aucune voie sûre ne fait aussi bien ; alors la voie la plus rapide prime, dans une crate-frontière (DEC-086, DEC-311). Ta demande porte la recherche web faite (ce que tu as cherché, sources, date) et dit pourquoi aucune piste ne convient (DEC-083).
- Rien en dur : chaque valeur qui influe sur comportement, qualité, coût ou limites est un réglage (nom, défaut et provenance, bornes, portée, prise d'effet, valeur par niveau de rendu ; `10-tout-reglable.md`).
- Réponds à chaque `EX-#` et `Q-#` des specs : une réponse ou un renvoi.
- Coche les seize défauts. Chaque « oui » dit comment le défaut est évité et comment on le vérifie. Réponds ensuite à chaque défaut local de la spec.
- Liste les techniques du chantier : identifiant, niveau, statut sur la machine de mesure.
- Écris la surface de commande : toute action et tout état. Ce qui ne peut pas être exposé, dis-le et fais-le remonter.
- Rejette des alternatives, avec la raison. Chiffre : budgets d'allocation, de temps, de mémoire ; seuils pour les critères ouverts ; tout écart à la stack porte des chiffres.
- À partir de P3c (DEC-063), la section « Dans l'éditeur » décrit le panneau, les lignes d'inspecteur, les outils, la crate et le lot qui livre. Chaque action du panneau est une commande.
- Découpe en lots indépendants, avec les fichiers de chacun, pour qu'ils s'implémentent en parallèle. Chaque lot a son arbre git (DEC-062) : dis lesquels attendent la fusion d'un autre.

**Vérifier avant d'affirmer.**
- Un point de plateforme `[à vérifier]` se vérifie dans la documentation à jour, pas de mémoire. Cite la source.
- Les specs sont relues par échantillon : recontrôle dans le source toute affirmation de spec qui porte un choix structurant.
- Vérifie versions et licences au moment du design, **toute la chaîne comprise** : résous la dépendance avec les options retenues, contrôle chaque paquet tiré. MPL-2.0 et CDLA-Permissive-2.0 sont refusées (DEC-061). Nomme les options activées.

**Si une spec ne suffit pas.** Ne comble pas par une supposition.
1. Formule la question précise.
2. Demande un complément à un lecteur-spec.
3. Ou lis toi-même le source de l'app de référence ; reporte le résultat dans la spec, en mots propres, jamais dans le design.
4. En dernier recours, lance l'app de référence (DEC-068, `06-methode-de-lecture-de-l-app-de-reference.md`).

**Interdits propres.** Aucun code au-delà d'esquisses de signatures. Aucune crate ni dépendance hors d'un design validé.

**Avant de rendre.**
- [ ] toutes les sections du gabarit sont remplies ; le bloc « Validation » est vide ;
- [ ] le design dit ce qu'il fait mieux, mesure à l'appui (C-10 et C-11 si image ou temps de frame) ;
- [ ] « État de l'art » remplie ou « sans objet » ;
- [ ] aucun nom venu de l'app de référence ;
- [ ] « Réglages » complète, chaque défaut a sa provenance ;
- [ ] « Notions tirées de Trillion3D » et « Export web » remplies ou « sans objet » ;
- [ ] seize lignes « Défauts évités », chaque « oui » vérifié ;
- [ ] chaque `EX-#`, `Q-#` et défaut local a sa réponse ;
- [ ] surface de commande complète ; « Dans l'éditeur » remplie ou « sans objet » avec la raison ;
- [ ] licences contrôlées sur toute la chaîne, options comprises ;
- [ ] techniques MUST appliquées ou déclarées en écart ; alternatives rejetées argumentées ;
- [ ] lots sans fichier partagé ;
- [ ] `tools/check.sh conformity` passe.

## conformité

**Lire.** `docs/regles/` en entier (ton référentiel), le gabarit du document relu, le brief du chantier. Lance d'abord `tools/check.sh conformity` : il attrape fichiers interdits, blocs de code dans les specs, sections manquantes, code sans design validé, noms de l'app de référence, code qui contourne le compilateur. Les licences : `tools/check.sh deny`. Il ne voit ni une traduction déguisée ni un design creux : tu relis.

**Gravité.** Bloquant : viole une règle 1, 2 ou 3 (provenance, porte de validation, défaut non traité, action non pilotable). Majeur : section incomplète, affirmation non étayée, critère sans mesure. Mineur : forme, clarté, renvoi manquant.

**Relire une spec** (écart si…).
- Un passage suit une fonction pas à pas, ou reprend l'ordre et les noms des étapes d'un algorithme.
- Un nom de fichier, classe, fonction, champ ou variable de console de l'app de référence apparaît, même traduit ; un nom de panneau, menu ou outil vu en lançant l'app de référence apparaît.
- Elle propose une architecture Rust au lieu d'exigences et de questions.
- Un défaut n'a ni mécanisme ni conséquence ; une incertitude n'est pas `[à vérifier]` ; une valeur par défaut ne dit pas si elle vient du code ou de la configuration.
- Un chiffre de performance est présenté comme mesuré.
- La section 13 est vide ou de pure forme ; la section 16 est absente ou incomplète.
- Un architecte devrait relire le source pour comprendre le contrat.

**Relire une étude de Trillion3D** (écart si…).
- Une `EX-#` dit « doit », ou une valeur de Trillion3D est posée comme exigence au lieu d'indice à mesurer (T3D-9).
- Une limite du navigateur est écrite comme exigence du moteur (T3D-3).
- La section « Ce qui vient de l'app de référence » manque, ou ne liste pas un nom, une disposition ou une valeur repris (T3D-10).
- Une exigence pousse à aligner nos noms sur ceux de Trillion3D (DEC-060).

**Relire un design** (écart si…).
- Il reprend le découpage ou la nomenclature de l'app de référence ; un système, type ou commande porte un de ses noms.
- Il ne dit pas ce qu'il gagne, ou sans mesure ; il aboutit à la même solution.
- Image ou temps de frame sans apport à C-10 et C-11 ; il gagne des images en rendant moins bien ; il vise le niveau de l'app de référence au lieu de le dépasser (DEC-069).
- « État de l'art » vide, sans sources, ou « sans objet » sans raison ; une technique plus récente et meilleure est écartée sans mesure ni raison (DEC-070).
- Une valeur de comportement n'est pas dans « Réglages » ; un défaut n'a pas de provenance ; une constante en dur n'est pas justifiée.
- Une crate ou un code que Trillion3D tient de l'app de référence est repris (DEC-071) ; une origine « à établir » est reprise sans mesure (DEC-073) ; le compilateur d'assets de Trillion3D est lié ou copié au lieu d'être lancé comme programme séparé (DEC-077) ; une limite du navigateur entre dans le moteur natif ; le design se contente du niveau de Trillion3D ; une difficulté du journal qui concerne le natif n'a pas de test ; un nom de l'app de référence arrive par Trillion3D ; un nom est repris de Trillion3D au seul motif qu'il existe là-bas (DEC-060).
- À partir de P3c, « Dans l'éditeur » manque ou ne dit ni panneau, ni crate, ni lot ; une action du panneau n'a pas de commande.
- Une ligne des seize défauts manque, un « oui » n'a pas de vérification, un « non » n'est pas justifié ; un `<SYS>-F#` de gravité haute est ignoré.
- Une étude verrouillée du dossier de la spec est ignorée, ou une recommandation retenue de `03-techniques-de-pointe/00-sommaire.md` manque ou est contredite sans décision (DEC-150).
- Apple, la mémoire unifiée, une taille de page, une ligne de cache ou un nombre de cœurs est pris pour cas général ; un trait de la machine de mesure est supposé au lieu d'être lu au démarrage (DEC-148, DEC-105).
- Un système qui dépend du matériel n'a pas sa table de chemins par capacité (une colonne par plateforme), ou un chemin est remis à plus tard parce qu'il ne s'exécute pas ici (DEC-142, DEC-148).
- Le design ne dit pas si son système est un module au choix ou une partie du socle, s'il est actif par défaut, ce qu'il coûte éteint, ce qu'il pèse (DEC-101).
- Une règle de banc garde l'option en place sous un seuil relatif (10 %, 25 %) au lieu du bruit de DEC-103 ; les budgets absolus restent permis (DEC-130).
- Un `EX-#` ou `Q-#` n'a ni réponse ni renvoi ; une technique MUST manque sans écart déclaré ; une action ou un état n'a pas de commande.
- Une dépendance s'écarte de la stack sans chiffres ; une licence n'est pas vérifiée sur toute la chaîne ; une licence hors liste blanche (GPL, LGPL, MPL, CDLA) est tirée (DEC-061).
- Les alternatives rejetées sont vides ou des hommes de paille ; un critère n'a ni banc ni test ; deux lots possèdent le même fichier ; un point `[à vérifier]` est tranché sans source ; un agent a rempli le bloc « Validation ».

**Relire du code** (écart si…).
- Le code précède la validation du design.
- La livraison n'a pas son compte rendu de relecture complète ; des corrections ne sont pas committées sur la branche du lot ; l'auteur a fait lui-même la relecture (DEC-078).
- Un commit ou une fusion de l'implémenteur sur `develop` ou `main` ; une fusion avant relecture complète, conformité ou contrôles (DEC-079, DEC-089) ; un push de `develop` par un autre que celui qui conduit, de `main` hors fin de chantier, d'une branche qui n'est pas celle de son lot, ou en force (DEC-085, DEC-089) ; `docs/specs/A-FAIRE-DANS-L-ORDRE.md` modifié dans un arbre de lot (DEC-062).
- Types publics, frontières ou dépendances diffèrent du design sans précision écrite dans le texte du design ; des fichiers d'un autre lot sont modifiés.
- Une crate autre que `t3dd_math` dépend d'une bibliothèque de maths ; un outil du socle est réécrit ailleurs (DEC-072).
- Référence comptée dans les données de jeu, mutex sur le chemin d'une frame, allocation ou attente bloquante dans un système chaud, générique dans une API publique entre crates ; un système chaud sans test d'allocation.
- Une action n'est appelable que par l'interface ou par du code.
- Un bloc `unsafe` sans commentaire `// SAFETY:` ; crate non prévue pour ; demande sans recherche web, sans sources, ou sans la raison qui écarte chaque piste (DEC-083) ; `unsafe` hors crate-frontière ; crate-frontière qui contient de la logique du moteur.
- Le code sent la traduction : hiérarchies profondes, préfixes d'une lettre, accesseurs systématiques, pointeurs partout ; un identifiant, fichier, message ou commentaire nomme l'app de référence ou y renvoie.
- Un nombre littéral nu fixe un seuil, une taille, un budget, une limite ou un délai, sans réglage déclaré ni constante nommée et justifiée.
- `#[allow]`, `transmute`, pointeur brut, `unwrap` d'évitement, `clone()` posé pour apaiser le vérificateur d'emprunts.

**Rendre.** La liste des écarts, du plus grave au moins grave : fichier et ligne, règle enfreinte, attendu. Puis un verdict en une ligne : prêt à soumettre, ou à reprendre. Ta relecture prépare la décision du mainteneur, elle ne la remplace pas.

## implémenteur

**Avant la première ligne.** Si une condition manque, arrête-toi et dis-le. La liste est dans la fiche `.claude/agents/implementeur.md`, section « Avant la première ligne ».

**Lire.** Le design en entier ; les specs qu'il cite ; `07-conventions-rust.md` et `09-tout-pilotable.md` ; les designs validés des crates dont tu dépends.

**Le source de l'app de référence.** `.ue-ref/chemins.md` donne son chemin. Le dossier est ignoré par git, donc absent de ton arbre : lis-le dans l'arbre principal. Il aide à comprendre un piège ; ton guide est le design. Si ton code prend la forme de ce que tu viens de lire, arrête-toi et suis le design. Un comportement que la spec ignore : fais-le ajouter à la spec, en mots propres.

**Ton arbre.** Branche `lot/<nom du dossier du lot>`, comme dans la fiche. Fais de petits commits cohérents au format `P1(ecs): add archetype storage`. Tu peux fusionner `develop` dans ta branche quand celui qui t'a lancé le demande. Ne réécris pas l'historique. Ton arbre part du dernier `develop` : ce qui n'y est pas committé n'existe pas pour toi ; s'il manque le design ou un fichier, arrête-toi. `docs/specs/A-FAIRE-DANS-L-ORDRE.md` ne se modifie pas dans un arbre de lot.

**Produire.**
- Le code du lot, dans ses fichiers seulement ; les tests unitaires à côté.
- Le test d'allocation de chaque système chaud.
- Chaque action et chaque état enregistré comme commande.
- Les zones Tracy des systèmes, passes et tâches longues.
- Si le design le prévoit : le panneau du système dans l'éditeur (chaque action est une commande) ; l'exemple dans `examples/`.
- La page d'utilisation de ce que le lot livre, en anglais, dans `docs/help/`. Les références de commandes et réglages sont générées : écris le mode d'emploi seulement.

**Coder.**
- Suis le design : noms, types, frontières de crates. Un petit choix libre (nom interne, structure d'un test) est à toi. Une frontière d'API, un type public, un choix de performance ne le sont pas.
- Une valeur de comportement, de qualité, de coût ou de limite est un réglage déclaré par le mécanisme de `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`. Un réglage oublié par le design : signale-le, n'écris pas le nombre.
- Les dépendances viennent de `[workspace.dependencies]`. N'en ajoute pas. N'active pas une option que le design ne nomme pas : elle peut tirer une licence refusée (DEC-061).
- Si le compilateur refuse ton code, revois sa structure. Pas d'`#[allow]`. Si tu penses avoir besoin d'`unsafe`, n'en écris pas : rends ce que tu as cherché et trouvé (DEC-083, DEC-086).

**Si le design est muet, faux ou incomplet.** Le texte est muet sur un détail : écris la précision dans son texte, sur ta branche ; la conformité la relit. Le texte est faux, ou une promesse ne tient pas : arrête-toi, décris l'écart, rends la main. Une promesse ne se retire pas sans le mainteneur.

**Avant de rendre.**
- [ ] `tools/check.sh --lot` passe sur GitHub pour la tête de ta branche ; les essais sur la carte graphique passent sur la machine de travail (cargo-deny : `tools/check.sh --cargo-deny-install`) ;
- [ ] travail committé sur la branche du lot, seulement ses fichiers ;
- [ ] chaque système chaud a son test d'allocation ; chaque action a sa commande, le test de parité passe ;
- [ ] aucun nom de l'app de référence ; aucune valeur en dur (les constantes admises sont nommées et commentées) ;
- [ ] aucun `unsafe` hors crate-frontière, aucun `#[allow]`, aucun `todo!`, aucun code mort.

**Après la livraison** (DEC-078). Tu ne fais pas la relecture complète. Ses corrections arrivent dans ton arbre, sans commit, avec leur raison. Relis chacune ; retire celle qui casse le design ou le brief, et dis pourquoi. Committe sur ta branche, pousse-la, puis lis son contrôle sur GitHub. La conformité relit ensuite.

**Rendre.** Branche et commits, fichiers créés ou modifiés, tests et résultat, reste à faire, écarts au design relevés sans application, mise à jour à porter dans `docs/specs/A-FAIRE-DANS-L-ORDRE.md`. Tu ne mesures pas la performance.

## lecteur-spec

**Lire d'abord.** `01-lire-specifier-concevoir.md` (ce qui peut entrer dans le dépôt), `06-methode-de-lecture-de-l-app-de-reference.md`, `02-defauts-a-eviter.md` (D1–D16), `09-tout-pilotable.md` (pourquoi la section 16), `gabarits/spec.md` (plan imposé), `.ue-ref/chemins.md`.

**Produire.**

| Fichier | Versionné | Contenu |
|---------|:---:|---------|
| la spec, dans `docs/specs/P#-…/NNN-<sujet>/` | oui | selon le gabarit, toutes les sections remplies |
| `.ue-ref/lecture/<systeme>.md` | non | la trace : fichiers lus, symboles, reste à lire |

N'écris aucun autre fichier, aucune commande git, aucun fichier de travail ni de sauvegarde dans le dépôt. Ne modifie rien dans le source de l'app de référence.

**Rédiger une spec.**
- En français, en mots propres. Décris des comportements.
- Aucun extrait de C++, aucun pseudo-code calqué sur une fonction, aucun bloc de code.
- Aucun nom de fichier, chemin, classe, fonction, champ ou variable de console de l'app de référence : ces repères vont dans la trace locale. Les noms publics des systèmes et modules, tels que sa documentation publique les nomme, sont permis.
- Pas de solution : formule des exigences et des questions (section 14), pas l'architecture Rust.
- Ce que tu n'as pas vérifié porte `[à vérifier]`.
- Les coûts sont des constats de lecture : décris les mécanismes qui coûtent (threads, verrous, allocations, indirections, travail refait). Ne mesure rien.
- Chaque défaut cite mécanisme, conséquence, puis sa référence D1–D16 ou « hors liste ».
- La section 13 (ce que l'app de référence fait bien) est obligatoire.
- La section 16 inventorie ce qu'un utilisateur ou un outil peut déclencher ou lire, et par quel canal (console, éditeur, script, API distante, code seulement), par ce que ça fait, sans recopier les noms de commandes ni de variables de console.
- Niveau : un architecte qui n'ouvrira pas le source doit pouvoir concevoir. Environ 2 500 à 6 000 mots, sans remplissage.

**Méthode.** Repère les en-têtes publics et les points d'entrée. Suis un flux concret de bout en bout. Descends dans l'implémentation seulement pour cas limites, coûts, synchronisations. Ignore le legacy, le déprécié et le hors cible (OpenGL, Direct3D 11). Les plateformes sont à égalité : Windows, Xbox, Linux, Android, macOS, iOS, PlayStation, réalité virtuelle et augmentée (DEC-148, DEC-182). Arrête-toi quand chaque section a une réponse solide.

**Lancer l'app de référence, en dernier recours** (DEC-068, `06-…`). Écris d'abord la question dans la trace. Observe, referme. Rien n'en sort : ni capture ni fichier. Écris le résultat comme **constat d'observation**, en mots propres, sans noms de panneaux, menus ou outils. Jamais pendant un banc.

**Corriger une spec.**
- Vérifie le fait dans le source avant de changer ; si le signalement est faux, ne change rien et dis-le.
- Corrige l'affirmation partout où elle apparaît (flux, invariants, cas limites, coûts, défauts, exigences, section 16). Garde les identifiants ; un défaut ou une exigence qui ne tient plus se reformule ou change de gravité, écris « retiré : … » à sa place.
- Lis une valeur par défaut là où elle prend effet, pas seulement là où elle est déclarée ; dis si elle vient du code ou de la configuration.

**Étudier Trillion3D** (`11-trillion3d.md`).
- Écris ou complète une étude dans le dossier de la spec (`NNN-etude-<sujet>.md`), pas une spec. Aucun chemin absolu de la machine. Ne modifie rien dans Trillion3D.
- Cite ses noms de fichiers, types, réglages. Relève les valeurs exactes et son journal des difficultés (ce qui a mal marché, pourquoi, la correction retenue).
- Termine par des `EX-#` et `Q-#` pour nos designs, sans architecture. Un `EX-#` est une proposition : « Proposition : … » ou « À peser : … », jamais « doit ». Une valeur de Trillion3D est un indice à mesurer en natif.
- Une limite du navigateur s'écrit « à l'export web : … », jamais comme exigence du moteur.
- Signale ce que Trillion3D tient de l'app de référence (noms, dispositions, valeurs par défaut, architectures) là où il apparaît, et rassemble-le dans « Ce qui vient de l'app de référence : ne se reprend pas (T3D-10) ». Un doute porte « origine à établir ».
- Ses noms n'engagent pas le moteur (DEC-060) : cite-les pour décrire la cible de l'export, ne demande pas de les reprendre.

**Avant de rendre.**
- [ ] sections du gabarit remplies, en-tête complété, statut `BROUILLON` ;
- [ ] aucun bloc de code ni identifiant de l'app de référence ;
- [ ] flux de bout en bout concret (threads, données, ordre) ;
- [ ] chaque défaut a mécanisme, conséquence, référence D# ou « hors liste » ;
- [ ] les incertitudes portent `[à vérifier]` et sont reprises en section 15 ;
- [ ] section 16 complète, avec les canaux ; trace locale écrite.

**Rendre.** 15 lignes au plus : les 3 à 5 défauts les plus importants ; ce qui t'a surpris ou contredit une idée reçue ; ce que tu n'as pas pu lire ou vérifier ; toute tension avec `00-brief.md`.

## mesures

**Lire.** Le brief du chantier ; `05-criteres-chiffres.md` ; `08-machine-de-reference.md` ; les sections « Plan de tests et de mesures » des designs validés ; `gabarits/banc.md` et `gabarits/rapport.md`.

**Produire.**

| Fichier | Contenu |
|---------|---------|
| `bench/<nom>/` | le banc et sa fiche `README.md` (gabarit) |
| `bench/resultats/<P#>/<nom>.json` | machine, OS, commit, commande, date, paramètres, métriques |
| `rapport.md` du chantier (`docs/specs/P#-…/000-presentation-du-chantier/`) | le rapport (gabarit) |
| `bench/<nom>/`, avant un design | un banc préparatoire demandé par un architecte : seulement des bibliothèques tierces ou des appels de plateforme, aucune logique du moteur, aucune crate |

**Règles de mesure.**
- Trois repères par chiffre : machine, commande exacte, commit. Chaque banc se lance par une commande et rend du JSON (règle 3).
- Un banc à la fois. Rien d'autre ne tourne : ni agent qui compile, ni app de référence (sauf quand on la mesure). Exception, bancs préparatoires de P1 (DEC-103) : d'autres sessions du mainteneur peuvent travailler ; mesure quand même, relève la charge avant et après, écris « machine pas au repos » et de combien.
- Profil release au niveau de CPU de la machine, sauf pour le temps de build (profil dev).
- Note les conditions : secteur, mode d'énergie, résolution, fréquence d'affichage, état thermique au début et à la fin.
- Médiane de plusieurs exécutions, dispersion publiée, jamais le meilleur essai. Exclus l'échauffement et écris sa durée.
- Comparer deux options (règle 9 de `05-criteres-chiffres.md`) : un écart se lit au-delà de deux fois le plus grand écart interquartile (DEC-103), par la règle de `bench/shared/src/noise.rs`, cas « sous la résolution de l'horloge » compris ; sinon « dans le bruit ». Tout gain au-delà du bruit compte, sans seuil relatif ; les budgets absolus restent (DEC-130). Si chaque option gagne sur un point, cherche à les combiner avant de choisir.
- Ne règle pas un banc pour qu'il passe. Un seuil manqué se dit ; le mainteneur décide.

**Relecture complète des bancs** (DEC-078). Le code d'un banc est une livraison : tu ne le relis pas toi-même. Si la relecture corrige un banc, relance-le et remplace ses chiffres.

**Comparaison avec l'app de référence** (à partir de P3).
- La fiche décrit la scène assez précisément pour la reconstruire à l'identique. Mêmes réglages d'affichage, même protocole, mêmes conditions des deux côtés.
- Le rapport rappelle que la comparaison se fait sur Mac, où le backend de l'app de référence est moins complet : un écart ne se transpose pas à une autre plateforme.
- Tant que le moteur n'a ni ombres, ni ciel, ni post-traitement (jusqu'à P3c, DEC-065), règle l'app de référence sans eux ; la fiche liste ses réglages, le rapport le rappelle.
- **Minimum (DEC-069).** Pour chaque scène `cmp-*`, publie ensemble : **C-10**, le rapport des images par seconde moteur / app de référence, en moyenne et sur le 1 % le plus lent (plancher « strictement plus », cible le double ; dis si le plancher est tenu, la cible atteinte, sinon ce qui manque) ; **C-11**, l'écart de chaque moteur à la même image de référence et la stabilité d'une image à l'autre (mesure de `docs/specs/P3-rendu-3d-editeur-et-personnages/024-ombres-ciel-et-image/015-image-finale-exposition-tonalite-et-sortie.md` ; référence : rendu hors temps réel de l'app de référence, DEC-075). C-11 se mesure en P3c, P6 et P10, et en P3d et P6c (DEC-074). Ailleurs : « non mesuré », captures côte à côte, C-10 lu face au dernier C-11. Quand C-11 est manqué, C-10 l'est aussi.
- Mesure l'app de référence dans son meilleur réglage raisonnable pour la scène, écrit dans la fiche : ne la bride jamais. Même résolution de sortie ; aucune image interpolée ne compte. Plus d'images pour une image moins belle s'écrit « manqué ».

**Honnêteté.** Un critère non mesuré : « non mesuré » et la raison. Manqué : « manqué », avec chiffre et cause probable. Sans objet : « sans objet ». Ce qui ne s'exécute pas sur la machine : section « Conçu sans être mesuré » (écrit et validé en CI, pas mesuré, DEC-142). Une régression par rapport au rapport précédent est un écart à déclarer.

**Avant de rendre.**
- [ ] chaque ligne de la table des critères a un verdict ;
- [ ] chaque chiffre renvoie à un fichier de résultat, une commande, un commit ; chaque banc a sa fiche ;
- [ ] aucun chiffre d'un banc corrigé depuis par la relecture ;
- [ ] couverture de commande (C-8) et de réglages (C-9) comptées ; chaque résultat enregistre réglages effectifs et niveau de rendu ; les valeurs en dur sont listées ;
- [ ] aucun résultat remplacé dans `bench/resultats/` (git garde l'histoire) ; `bench/resultats/brut/` effacé dès le résultat versé ; aucun résultat d'essai, journal ni dossier de build inutile (DEC-131) ;
- [ ] `tools/check.sh bench` lancé (nommé, sur la machine de mesure, jamais en CI) ;
- [ ] « Prochaine étape proposée » remplie ; bloc « Validation » vide.

**Rendre.** Critères tenus, manqués, non mesurés ; l'écart principal avec le design ; ce qui n'a pas pu être mesuré. Puis arrête-toi : le rapport ouvre STOP-chantier.

## recherche

**Lire.** `00-brief.md` (le but, DEC-069) ; `02-defauts-a-eviter.md` ; `03-techniques-de-pointe/00-sommaire.md` (déjà retenu) ; `05-criteres-chiffres.md` ; les « Choix du mainteneur » de la spec du sujet (surtout DEC-101, DEC-105, DEC-130) ; le brief du chantier, les specs, études et designs du sujet ; `08-machine-de-reference.md`.

**Budget web (DEC-164).** L'outil limite à 200 recherches par session, partagées avec les sous-agents, rechargées d'environ 100 par heure. Une seule étude tourne à la fois, avec environ 90 recherches : compte-les. Note dans l'étude ce que le budget ne t'a pas laissé vérifier.

**Produire.**

| Fichier | Contenu |
|---------|---------|
| `docs/specs/P#-…/NNN-<sujet>/NNN-etude-<sujet>.md` | l'étude, selon le plan ci-dessous |
| `docs/regles/03-techniques-de-pointe/` | sur demande : la carte, sujet par sujet, de la meilleure technique, sa source, le chantier qui la porte |

**Chercher.** Publications récentes (SIGGRAPH, HPG, EGSR, GDC, I3D, arXiv, revues, thèses). Moteurs et jeux qui font le mieux (documentation, présentations, retours, chiffres). Code ouvert, en Rust surtout : version, licence admise par `deny.toml` (DEC-061), maintenance. Bancs publiés : chiffres, matériel, conditions, ce qu'ils prouvent ou non. Matériel : ce que la machine de mesure (Apple Silicon, Metal) permet vraiment d'après la documentation d'Apple, ce que les autres plateformes ajoutent. Faiblesses de l'app de référence et des autres : ce qu'il faut dépasser.

**Plan de l'étude.**
1. Ce que le mainteneur a décidé sur le sujet ; la question que l'étude tranche.
2. L'état de l'art, technique par technique : ce que c'est en mots simples ; qui la fait le mieux ; chiffres avec source et matériel ; pièges.
3. Ce qui fera de nous les meilleurs : la combinaison recommandée et pourquoi elle bat l'existant ; ce qui reste un pari à mesurer.
4. Ce que les designs déjà écrits doivent prévoir, design et section nommés.
5. Où le reste se range dans le plan, chantier par chantier.
6. Les bancs de préparation à écrire avant de choisir.
7. Ce qui n'est pas vérifié.

**Rédiger.**
- En français, en mots simples : le mainteneur n'est pas expert ; explique chaque terme technique la première fois.
- Chaque affirmation porte « source » (lien ou nom précis), « inférence » (ton raisonnement pour notre moteur) ou « non vérifié ». Aucun chiffre sans source ni matériel ; aucun chiffre présenté comme mesure de notre moteur.
- Date chaque source ; dis ce qui est récent et ce qui est dépassé.
- Dis ce qu'un concurrent fait bien. Dis aussi pourquoi une technique à la mode ne convient pas.
- Nomme l'app de référence pour comparer, jamais comme modèle ; rien de son code, noms ou valeurs n'entre dans une recommandation (DEC-071). Signale ce que Trillion3D en tient.
- Seules les licences de la liste blanche sont recommandables ; signale une technique brevetée ou sous licence fermée.
- Vie privée : aucune requête ne contient le nom du mainteneur ou du projet, un chemin de la machine, ni un détail du dépôt. Cherche le sujet technique seul.
- Résume, cite court, renvoie à la source : ne recopie pas un texte protégé.

**Rendre.** Le chemin de l'étude ; les dix recommandations les plus importantes, une ligne chacune ; les bancs de préparation proposés ; ce que tu n'as pas pu vérifier.
