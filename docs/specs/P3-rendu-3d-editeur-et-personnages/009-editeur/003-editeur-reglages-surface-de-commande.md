# editeur-reglages — 9. Surface de commande … Dans l'éditeur
Index : [001-editeur-reglages-sommaire-et-validation.md](001-editeur-reglages-sommaire-et-validation.md)

## 9. Surface de commande

La fenêtre n'a **aucune commande à elle pour écrire un réglage** : les deux commandes d'aujourd'hui
(`preview.setting.set`, `preview.setting.clear`, nommées `editor.setting.*` au pas 2 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`)
disparaissent au lot L1, qui fait appeler à la fenêtre les seules `setting.*` dans la cible choisie (demande
E, versée dans `009-editeur-sommaire-et-validation.md` §9). Ce qu'elle appelle :

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `editor.settings.open` (existe ; tous ses arguments au pas 2 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, une seule extension) | `page?`, `search?`, `name?` (ouvrir sur cette ligne) | — | ouvre la fenêtre ou la ramène devant ; dès L4, `page` nomme une page tirée du schéma | non | — |
| `editor.settings.close` (existe) | — | — | ferme (comme OK, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/007-mires-calibreur-dans-l-editeur.md` §3.14.2 F) | non | — |
| `setting.get_schema` | `format: index` | schéma et empreinte | les pages, les lignes, les contrôles | non | — |
| `setting.list` | `cursor?`, `limit?` | valeurs, source gagnante, unité, état du module | les valeurs à l'ouverture | non | — |
| `setting.get`, `setting.source.list`, `setting.pending.list` | `names` ; `name` | état, provenance, attentes | marque, bulle, attente | non | — |
| `setting.set`, `setting.clear` | `name`, `value`, `dry_run?` ; `names` pour `setting.clear` | état relu | la valeur pendant le geste (séance) ; la cible « Essai » | oui, retour par le résultat | `setting.changed` |
| `setting.save` | `names`, `to: all_projects \| project \| user`, `keep_in_session: false` | fichiers écrits | la fin d'un geste vers « Global » ou « Ce projet » ; « Mettre dans le projet » et « Mettre en global » d'une valeur d'essai | oui, retour par le résultat (`backup.restore`, puis `setting.import` des valeurs rendues) | `setting.file.changed` |
| `setting.project.set`, `setting.all_projects.set`, `setting.user.set` | `name`, `value`, `dry_run` | verdict, `setting.masked` | l'essai à blanc du début de geste (`dry_run: true`, rien d'écrit) ; « Mettre dans le projet » d'une valeur Global (`setting.project.set`) | oui, retour `backup.restore` (copie gardée) | `setting.changed`, `setting.file.changed` (hors essai à blanc) |
| `setting.project.clear`, `setting.all_projects.clear`, `setting.user.clear` | `names` | ce qui reparaît | « Revenir au niveau du dessus », « Retirer de… » | oui, retour `backup.restore` (copie gardée) | `setting.changed`, `setting.file.changed` |
| `scene.setting.set`, `scene.setting.clear` (L7) | `name`, `value` / `name` | valeur et source | la cible « Cette scène » ; un pas d'annulation | oui : un pas (`history.undo`), `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` | `scene.changed`, `setting.changed` |
| `setting.platform.list`, `.set`, `.clear`, `.create` (L8) | `platform`, … | | « Pour une plateforme… » | `.list` : non ; les autres : oui, retour `backup.restore` (copie gardée) | idem |
| `setting.selector.list`, `setting.profile.list`, `.describe`, `.diff`, `.set` (L8) | | | la page « Niveaux » | `.set` : oui, retour `backup.restore` (copie gardée) ; les lectures : non | idem |
| `setting.machine.check` (L8) | `machines?`, `prefix?` | valeurs par machine synthétique | « Voir sur d'autres machines » | non | — |
| `setting.file.list`, `setting.file.reload`, `setting.file.check` (L6) | `path?` | fichiers, lignes gardées, changés sur le disque | le volet des fichiers, « Relire » | `.reload` : oui, retour par le résultat (`backup.restore` de la copie gardée quand le fichier avait changé) ; les lectures : non | `setting.file.changed` |
| `backup.list`, `backup.restore` (L6) | `path` ; la version choisie | versions d'avant ; fichier remis | « Versions précédentes… », suivi de `setting.file.reload {path}` | `.list` : non ; `.restore` : oui, les versions remplacées gardées à leur tour, `backup.restore {group}` de nouveau (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | `setting.file.changed`, `setting.changed` |
| `setting.export`, `setting.import`, `setting.diff` (L6) | `path` (boîte du système) | fichier écrit ; valeurs posées dans la séance ; différences | le menu de la fenêtre | `export` sans `path` et `diff` : non ; `export {path}` sur un fichier qui existe : oui, retour `backup.restore` ; `import` : oui, retour par le résultat | `setting.changed` |
| `module.describe` (L3) | `name` | sa description, dont `reloadable` | « Recharger le module » seulement pour un module qui le permet | non | — |
| `editor.setting.copy_name` (L3, commande de l'éditeur) | `name` | — | « Copier le nom » du menu d'une ligne : le nom technique dans le presse-papiers du système | non | — |
| `module.enable`, `module.disable` (L3) | `name` ; `cascade` (vrai pour « Recharger le module ») | | « Allumer », « Recharger le module » | `enable` : non ; `disable` : oui, retour `module.enable` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`) | `module.*` |
| `confirmation.list`, `confirmation.approve`, `confirmation.reject` (L9) | `token` | | les demandes d'un agent sur un réglage `admin` | `list` : non ; `approve` : selon la commande confirmée ; `reject` : oui, retour par le résultat (`docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`) | `confirmation.resolved` |

La colonne reprend `001-socle-du-moteur-et-reglages/201-reglages-decision-023-destructrice.md`, `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/001-commandes-sommaire-et-validation.md`, `docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md` et `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` ; la personne
devant l'éditeur n'a pas d'accord à donner pour une commande dont le retour est gardé.

**États lisibles sans la fenêtre** : la cible choisie (`setting.get {names: ["editor.settings.save_target"]}`),
les valeurs et leur provenance (les commandes ci-dessus) ; l'état de la fenêtre elle-même (ouverte, page,
ligne) entre dans `editor.state.get` au pas 3 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`. Rien n'est accessible par la seule fenêtre :
la garde de L1 le tient.

### Réglages

| Réglage | Type | Défaut, et d'où il vient | Bornes | Unité | Portée | Prise d'effet | Valeur par niveau de rendu |
|---------|------|--------------------------|--------|-------|--------|:---:|----------------------------|
| `editor.settings.save_target` | choix : `auto`, `all_projects` (affiché « Global »), `project`, `trial` | `auto` ; le choix du mainteneur (questionnaire du 2026-12-03) : un réglage du moteur ou d'un module « Dans ce projet », une préférence de l'éditeur « En global » | — | — | utilisateur ; sources Global (`all_projects`, dès la demande A), joueur, séance ; un choix fait dans la fenêtre vit en séance et part à sa fermeture (§3.4) | immédiat | — |
| `editor.engine_host.start_wait_ms` (décision intégrée 1, point 5) | entier, ms | 10 000 ; raisonnement : un démarrage de l'hôte lit la machine et les fichiers du projet, en parallèle de l'ouverture de la fenêtre ; la borne garde l'éditeur ouvrable sur une machine lente ou un disque qui ne répond pas ; à fixer par le banc `bench/editeur-reglages`, scénario « ouverture » | 100 à 120 000 | ms | globale ; sources ligne de commande et séance (lu avant que l'hôte ne réponde) | au prochain lancement | — |
| `editor.engine_host.stop_margin_ms` (décision intégrée 2, point 15) | entier, ms | 2 000 ; à mesurer : dix fois ce que prend un arrêt de l'hôte dans les essais de la façade, sur une machine chargée ; ce que l'arrêt prend en plus du budget des fichiers de la personne (modules, ordonnanceur, journal) | 0 à 60 000 | ms | globale ; sources fichier du joueur et séance (`--host-stop-margin` l'écrit en séance, et passe donc devant le fichier) | lu au moment d'attendre (la fermeture, un hôte redémarré), tel que l'hôte le tient ; avant que l'hôte ne réponde, la ligne de commande sinon le défaut | — |
| `editor.engine_host.restart_wait_factor` (décision intégrée 2, point 15) | entier, rapport | 4 ; raisonnement : la décision de l'agent qui conduit (revue du tour 4), quatre fois l'attente d'une fermeture | 1 à 100 | rapport | globale ; sources fichier du joueur et séance (`--host-restart-factor` l'écrit en séance) | lu au moment d'attendre, tel que l'hôte le tient | — |
| `editor.engine_host.events_per_read` (décision intégrée 2, point 19) | entier, compte | 64 ; raisonnement : une page d'une rafale d'écritures, de l'ordre d'une page de `setting.list` | 1 à 4 096 | événements | globale ; sources fichier du joueur et séance | à la lecture suivante | — |
| `editor.engine_host.switch_poll_ms` | entier, ms | 100 ; raisonnement : un dixième de seconde, le délai qu'une personne prend pour immédiat | 10 à 10 000 | ms | globale ; sources fichier du joueur et séance | à la lecture suivante | — |
| `editor.engine_host.ask_again_ms` (demande 288) | entier, ms | 1 000 ; raisonnement : une seconde, assez tôt pour une personne qui attend, et un appel par seconde ne coûte rien | 50 à 60 000 | ms | globale ; sources fichier du joueur et séance | au refus suivant | — |
| `editor.dev_tools.repository` (décision intégrée 6, point 5, brouillon ; construction `dev-tools` seulement) | chemin ou `auto` | `auto` : un mot du réglage, comme `dev.check.shell` ; le fournisseur `dev` applique la règle, jamais le registre : le premier dossier au-dessus du programme de l'éditeur qui tient l'outillage du dépôt (un `Cargo.toml` à côté de `xtask/Cargo.toml`) ; raisonnement : un éditeur construit dans le dépôt ou dans un de ses arbres de travail trouve le sien | **bornes** : `auto`, ou un chemin absolu d'un octet à la longueur d'un chemin du moteur, sans caractère de contrôle ; **vérifié par le fournisseur, hors des bornes** : le dossier existe et tient l'outillage | octets | globale ; sources Global, fichier du joueur, séance (la famille `editor.*`) ; **`admin`** : il choisit où un programme est lancé ; un agent l'écrit après l'accord d'une personne | relu à chaque naissance du fil du transport et à chaque `command.provider.enable` (« Réessayer ») | — |
| `editor.dev_tools.call_wait_ms` (décision intégrée 6, point 4, brouillon ; construction `dev-tools` seulement) | entier, ms | 600 000 ; raisonnement : le premier appel après un changement de l'outillage le reconstruit, ce qui prend des minutes sur une machine chargée ; `to_measure` : `bench/editeur-reglages`, scénario « outillage, premier appel » (L10), son p99 avec la marge que sa fiche justifie | 1 000 à la plus longue échéance de la crate du transport (`LONGEST_CALL_WAIT`, 3 600 000), qu'il ne peut pas dépasser | ms | globale ; sources Global, fichier du joueur, séance | à l'appel suivant | — |
| `editor.dev_tools.queue_capacity` (décision intégrée 6, point 4, brouillon ; construction `dev-tools` seulement) | entier | 64 ; raisonnement : la page a trente-trois lignes, chacune au plus un essai à blanc en vol, plus ses lectures ; le double laisse la place à un agent qui appelle en même temps ; `to_measure` : `bench/editeur-reglages`, scénario « outillage, appel » (L10), la plus longue liste d'attente vue sous une rafale d'un agent ; au-delà, `command.busy` | 1 à 4 096 | appels | globale ; sources Global, fichier du joueur, séance | relu à chaque naissance du fil du transport et à chaque `command.provider.enable` | — |
| `editor.dev_tools.stopped_look_ms` (décision intégrée 6, point 6, brouillon ; construction `dev-tools` seulement) | entier, ms | 100 ; raisonnement : un gel ne vient que du dehors et dure le temps d'une main (un `SIGSTOP` puis un `SIGCONT`) ; une pause courte ne prend presque rien à un cœur pendant le gel, et la fin d'un enfant dégelé se voit en moins d'un dixième de seconde ; sans gel, cette pause n'existe pas | 10 à 10 000 ; le minimum garde un enfant gelé longtemps de faire tourner le fil d'attente à vide | ms | globale ; sources Global, fichier du joueur, séance | à la prochaine pause | — |
| `editor.dev_tools.error_tail_bytes` (décision intégrée 6, point 4, brouillon ; construction `dev-tools` seulement) | entier, octets | 4 096 ; raisonnement : la fin d'une erreur de compilation, une cinquantaine de lignes de quatre-vingts caractères, assez pour dire pourquoi l'outil n'a pas été construit, sans faire d'une réponse un journal | 0 à 65 536 | octets | globale ; sources Global, fichier du joueur, séance | à l'appel suivant | — |
| `editor.dev_tools.event_line_bytes` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `072-le-transport-d-un-fournisseur-de-commandes-par-processus` (archive), point 14, brouillon, décision de l'agent qui conduit, DEC-090 ; construction `dev-tools` seulement ; ligne ajoutée, les autres inchangées) | entier, octets | 4 096 ; raisonnement : la plus longue ligne d'événement de l'outillage porte un sujet et une demi-douzaine de champs nombres (`dev.check.step_done step=3 steps=12 passed=1 milliseconds=9`, moins de 200 octets) ; vingt fois cette longueur garde un champ texte à venir sans couper ; `to_measure` : `bench/editeur-reglages`, scénario « outillage, appel » (L10), la plus longue ligne d'événement vue | 256 à 65 536 (`EVENT_LINE_BYTES_LEAST` et `EVENT_LINE_BYTES_MOST` de la crate du transport) ; en bas, une ligne d'aujourd'hui avec sa marge ; en haut, une ligne d'événement n'est pas un document, et le tampon, fait une fois par transport, reste petit ; une ligne plus longue n'est pas passée à la page, son début va à la fin gardée | octets | globale ; sources Global, fichier du joueur, séance | relu à chaque naissance du fil du transport et à chaque `command.provider.enable` | — |

Repris tels quels, sans nouveau nom : `setting.user_save_delay_ms` (la fin d'un geste au clavier ou à la
molette), `setting.list_page_size` (la taille des pages lues à l'ouverture), `persist.backups_kept` (le
nombre de versions d'avant), `engine.stop.user_files_budget_ms` (l'attente des fichiers personnels à la
fermeture). Les tailles de la fenêtre et de ses champs sont des réglages `editor.*` et `controls.look.*`
d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, déclarés aux lots E1 et E2.

Constantes gardées en dur, et pourquoi chacune ne peut pas être un réglage :

| Constante | Valeur | Raison |
|-----------|--------|--------|
| une valeur en vol par ligne | 1 | une règle de forme : la dernière valeur remplace celle qui attend ; deux en vol pourraient arriver dans le désordre |
| le pas du rail d'un réglage du moteur, sa déclaration n'en donnant pas (`RAIL_STEPS`, décision intégrée 5) | environ 100 crans sur la plage : une puissance de dix fois 1, 2 ou 5, la plus proche du centième de la plage (le pas « rond » des échelles de graphiques, d3 `tickIncrement`) ; le champ écrit les décimales qu'il faut (jamais moins de `ENGINE_DECIMALS`) ; un entier, un pas entier | une règle de forme : assez de crans pour atteindre toute valeur qu'on lit, assez peu pour que chacun soit un geste ; un réglage de plus ne changerait que la finesse d'un glisser, la valeur exacte se tapant dans le champ |
| les quatre cibles | Global, Ce projet, Essai, Cette scène | elles nomment des sources de `001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §3.4 (Global par la demande A), dont le nombre et l'ordre sont une constante de ce design-là |

### Dans l'éditeur

| Ce que le système montre | Forme | Crate où ce code vit | Lot qui le livre | Commandes appelées |
|--------------------------|-------|----------------------|------------------|--------------------|
| la fenêtre Réglages branchée sur le moteur | fenêtre du système | `t3dd_editor` | L1 | `setting.get_schema`, `setting.list`, `setting.set`, `setting.clear` |
| la hiérarchie et la cible « Global · Ce projet · Essai », l'écriture une fois par geste, le retour d'un niveau | en-tête de la fenêtre | `t3dd_editor` | L2 | `setting.save`, `setting.*.set` à blanc, `setting.*.clear` |
| l'unité, la place de la marque, du nom technique et du cadenas dans la ligne, l'étiquette | composants | `t3dd_controls` | L2b | — |
| la ligne lisible (nom traduit, description, contrôle de formulaire, unité), la marque de niveau, la provenance, l'attente, le module éteint | lignes, bulles, bandeau | `t3dd_editor` | L3 | `setting.source.list`, `setting.pending.list`, `module.*` |
| les titres courts et les catégories de chaque réglage | déclarations des crates | les crates qui déclarent | L4b | — |
| les pages des modules | liste de pages | `t3dd_editor` | L4 | `setting.get_schema`, `module.list`, `module.describe` |
| la recherche et ses filtres | champ de recherche | `t3dd_editor` | L5 | — (sur les lignes) |
| versions d'avant, fichiers, export | menu de la fenêtre, volet, alerte du système | `t3dd_editor` | L6 | `backup.*`, `setting.file.*`, `setting.export`, `.import`, `.diff` |
| « Cette scène » | cible | `t3dd_editor` | L7 | `scene.setting.*` |
| plateformes, niveaux, autres machines | pages et menu de ligne | `t3dd_editor` | L8 | `setting.platform.*`, `setting.profile.*`, `setting.machine.check` |
| demandes des agents | ligne et notification du système | `t3dd_editor` | L9 | `confirmation.*` |
| la page « Développement » : les réglages de l'outillage du dépôt (décision intégrée 6, brouillon ; construction `dev-tools` seulement) | page de la fenêtre, la dernière de la liste | `t3dd_editor` | L3c | `command.provider.enable`, `.list` (demande P (4)) ; puis les commandes fédérées de l'outillage, par le registre de l'hôte : `dev.setting.describe`, `.list`, `.source.list`, `.set` (et son essai à blanc), `.clear`, `.save` (demande Q), nommées par le catalogue lu |

Composants : la ligne est un `SettingLine`, la cible un choix existant, la provenance une bulle et un volet
faits des composants de la liste (`009-editeur-sommaire-et-validation.md` §3.5). Se demandent à l'agent des composants, jamais dessinés
sur place (DEC-265) : **l'unité** derrière un nombre et un curseur (`NumberSpec`, curseur) ; **dans
`SettingLine`**, la place d'une marque de niveau après le nom, d'une seconde ligne en petit pour le nom
technique, et d'un glyphe (le cadenas) ; **une étiquette** qui ne se joue pas (le `Chip` est un bouton de
filtre). Ils sont le lot L2b (§14).

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Éditeur, vue 3D

**But (issue 331), à prouver par un essai** : La personne règle chaque geste de la vue 3D. Un débutant ne touche à rien et tout marche.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Aimantation générale** | allumer ou éteindre toute l'aimantation d'un geste | allumée | personne | oui | code présent selon l'issue ; tout le réglage : l'aimantation n'est pas construite ; l'outil est grisé | spec 009 (issue 331) |
| **Aimantation du déplacement** | allumer ou éteindre la grille de déplacement seule | allumée | personne | oui | code présent selon l'issue ; tout le réglage : pas d'aimantation | spec 009 (issue 331) |
| **Aimantation de la rotation** | allumer ou éteindre les pas d'angle seuls | allumée | personne | oui | code présent selon l'issue ; tout le réglage : pas d'aimantation | spec 009 (issue 331) |
| **Aimantation de la taille** | allumer ou éteindre les pas de taille seuls | éteinte | personne | oui | code présent selon l'issue ; tout le réglage : pas d'aimantation | spec 009 (issue 331) |
| **Suite des pas de déplacement** | choisir une suite décimale ou une suite de puissances de deux | décimale | personne | oui | code présent selon l'issue ; tout le réglage : la liste des pas existe (`editor.chart.grid_steps`), sans effet sans aimantation | spec 009 (issue 331) |
| **Suite des angles** | choisir des angles ronds ou des divisions du tour | angles ronds | personne | oui | code présent selon l'issue ; tout le réglage : la liste des angles existe (`editor.chart.angle_steps`), sans effet sans aimantation | spec 009 (issue 331) |
| **Taille en pour cent** | lire le pas de taille comme un pourcentage de la taille actuelle | non | personne | oui | code présent selon l'issue ; tout le réglage : pas d'aimantation | spec 009 (issue 331) |
| **Proportions gardées** | garder les proportions d'un objet dont les trois axes diffèrent | oui | personne | oui | code présent selon l'issue ; tout le réglage : la poignée de taille n'existe pas | spec 009 (issue 331) |
| **Aimanter à la surface** | poser l'objet sur la surface visée | non | personne | oui | tout | spec 009 (issue 331) |
| **Suivre la pente de la surface** | tourner l'objet selon la surface visée | oui | personne | oui | tout | spec 009 (issue 331) |
| **Écart à la surface** | garder une distance entre l'objet et la surface | 0 m | personne | oui | tout | spec 009 (issue 331) |
| **Aimanter au sommet** | coller un sommet de l'objet à un sommet voisin | à la touche | personne | oui | tout | spec 009 (issue 331) |
| **Aimanter le pivot au sommet** | coller le pivot, et pas l'objet, à un sommet | à la touche | personne | oui | tout | spec 009 (issue 331) |
| **Aimanter à un autre objet** | coller deux objets proches bord à bord | non | personne | oui | tout | spec 009 (issue 331) |
| **Distance d'accroche** | choisir à quelle distance un objet s'accroche | 1 m | personne | oui | tout | spec 009 (issue 331) |
| **Aimanter à un point d'attache** | coller un objet au point d'attache d'un autre | oui | personne | oui | tout | spec 009 (issue 331) |
| **Aimanter aux bords de l'écran** | coller un élément aux bords et au centre de l'image | non | personne | oui | tout | (issue 331) |
| **Repères d'accroche visibles** | montrer la ligne d'accroche et choisir sa couleur et son épaisseur | visibles | personne | oui | tout | (issue 331) |
| **Outil à plat** | employer une poignée réduite à deux axes | non | projet | oui | tout | (issue 331) |
| **Couches de profondeur** | nommer des couches et leur profondeur, puis y aimanter les objets | aucune | projet | oui | tout | (issue 331) |
| **Axe de profondeur** | choisir l'axe qui sépare les couches | Y | projet | oui | tout | (issue 331) |
| **Sélection au rectangle** | prendre plusieurs objets d'un seul glissé | oui | personne | oui | tout | spec 009 ; voir demande 276 (issue 331) |
| **Rectangle strict** | prendre seulement un objet entier, ou tout objet touché | touché | personne | oui | tout | spec 009 (issue 331) |
| **Objets cachés dans le rectangle** | prendre aussi un objet caché derrière un autre | non | personne | oui | tout | spec 009 (issue 331) |
| **Forme du rectangle** | choisir comment le glissé forme la zone de sélection | coin à coin | personne | oui | tout | (issue 331) |
| **Objets transparents au clic** | permettre de choisir un objet transparent | oui | personne | oui | tout | spec 009 (issue 331) |
| **Groupes au clic** | prendre tout le groupe, ou l'objet seul | groupe | personne | oui | tout | spec 009 (issue 331) |
| **Force du surlignage** | choisir l'intensité du surlignage | moyenne | personne | oui | tout | spec 009 (issue 331) |
| **Coins de sélection** | montrer des coins autour de l'objet choisi | non | personne | oui | tout | spec 009 (issue 331) |
| **Survol visible** | éclairer l'objet sous le pointeur | oui | personne | oui | tout | spec 009 (issue 331) |
| **Parties d'un objet** | montrer le contour des parties d'un objet choisi | oui | personne | oui | tout | (issue 331) |
| **Répétitions choisies une à une** | choisir une seule copie d'un ensemble d'objets répétés | oui | projet | oui | tout | (issue 331) |
| **Tolérance du clic** `editor.click.slop_px` | choisir la marge en pixels autour du pointeur | 5 px | personne | oui | le mouvement entre appui et relâche est borné (4 aujourd'hui, 5 px exigé) ; il manque la marge autour du pointeur | spec 009 (issue 331) |
| **Regard vertical inversé** | inverser le regard vers le haut | non | personne | oui | tout | spec 009 (issue 331) |
| **Orbite verticale inversée** | inverser la rotation verticale autour d'un objet | non | personne | oui | tout | spec 009 (issue 331) |
| **Glissement inversé** | inverser le glissement de la vue | non | personne | oui | tout | spec 009 (issue 331) |
| **Zoom glissé inversé** | inverser le zoom fait en glissant | non | personne | oui | tout | spec 009 (issue 331) |
| **Vitesse selon la distance** | ralentir la caméra près d'un objet et l'accélérer loin | oui | personne | oui | tout | spec 009 (issue 331) |
| **Glissement vertical du monde** | monter selon la verticale du monde, ou celle de l'écran | écran | personne | oui | le glissement suit le plan de l'écran ; il manque une action et une commande selon la verticale du monde | spec 009 (issue 331) |
| **Sens du pavé tactile en vue plate** | suivre le système, ou inverser le défilement | système | personne | oui | tout | spec 009 (issue 331) |
| **Zoom minimal en vue plate** | borner le zoom d'une vue sans perspective | 0,1 m | personne | oui | tout | spec 009 (issue 331) |
| **Manette dans la vue** | piloter la caméra avec une manette | non | personne | oui | tout | spec 009 (issue 331) |
| **Déplacement sans accélération** | suivre la souris au plus près pendant un déplacement | oui | personne | oui | glissement présent, mouvement brut à relier | spec 009 (issue 331) |
| **Vitesse de caméra par panneau** | garder une vitesse propre à chaque vue d'aperçu | oui | personne | oui | tout | spec 009 (issue 331) |
| **Zoom au pointeur en vue plate** | zoomer vers le pointeur dans une vue sans perspective | oui | personne | oui | tout | spec 009 (issue 331) |
| **Aperçu de la caméra choisie** | montrer l'image de la caméra choisie dans un coin | oui | personne | oui | tout | spec 009 (issue 331) |
| **Taille de l'aperçu de caméra** | choisir la taille de cette image | moyenne | personne | oui | tout | spec 009 (issue 331) |
| **Piloter un objet** | voir par la caméra pilotée pendant son déplacement | oui | personne | oui | tout | spec 009 (issue 331) |
| **Proportions de la caméra** | garder les bandes noires de la caméra dans la vue | oui | personne | oui | tout | spec 009 (issue 331) |
| **Axe gardé par la vue** | garder l'angle horizontal ou vertical quand la fenêtre change | horizontal | personne | oui | tout | (issue 331) |
| **Marges de sécurité** | montrer les marges d'action et de titre, leur taille et leur couleur | non | personne | oui | tout | (issue 331) |
| **Vue rendue par l'essai** | ramener la caméra à sa place d'avant l'essai du jeu | oui | personne | oui | tout | spec 009 (issue 331) |
| **Vues au pavé numérique** | choisir face, côté, dessus et opposés d'une touche | oui | personne | oui | tout | voir demande 278 (issue 331) |
| **Nombre de vues** | diviser la zone en une, deux, trois ou quatre vues | une | personne | oui | tout | spec 009 (issue 331) |
| **Point de vue de chaque vue** | choisir perspective, face, dos, dessus, dessous, gauche ou droite | perspective | personne | oui | tout | spec 009 (issue 331) |
| **Réglages gardés par vue** | garder pour chaque vue son mode, ses filtres et sa caméra | oui | personne | oui | tout | spec 009 (issue 331) |
| **Vues plates liées** | déplacer ensemble les vues sans perspective | oui | personne | oui | tout | spec 009 (issue 331) |
| **Vue immersive** | montrer la vue seule sur tout l'écran | à la touche | personne | oui | tout | spec 009 (issue 331) |
| **Vue du jeu** | cacher les aides de l'éditeur et montrer l'image du jeu | à la touche | personne | oui | tout | spec 009 (issue 331) |
| **Barre de la vue** | montrer ou cacher la barre d'outils de la vue | montrée | personne | oui | tout | spec 009 (issue 331) |
| **Place de la barre de la vue** | choisir le bord de la barre et ses étiquettes | en haut | personne | oui | tout | (issue 331) |
| **Menu du clic droit dans la vue** | ouvrir ou non un menu au clic droit | oui | personne | oui | tout | spec 009 (issue 331) |
| **Vue en temps réel** | redessiner sans cesse, ou seulement quand quelque chose change | au changement | personne | oui | code présent selon l'issue ; tout le réglage : le mode « temps réel » du menu n'est pas construit ; la vue se dessine au changement | spec 009 (issue 331) |
| **Angle de vue par vue** | choisir l'angle de vue de chaque vue | 60 degrés | personne | oui | `editor.chart.field_of_view_degrees` règle toutes les vues, pas chacune | spec 009 (issue 331) |
| **Repère des poignées** | suivre le monde, l'objet, le parent ou un repère libre | monde | personne | oui | tout | spec 009 (issue 331) |
| **Déplacement et rotation ensemble** | employer une poignée qui fait les deux | non | personne | oui | tout | spec 009 (issue 331) |
| **Rotation libre** | permettre la rotation en boule | non | personne | oui | tout | spec 009 (issue 331) |
| **Rotation face à l'écran** | montrer l'anneau face à la caméra | oui | personne | oui | tout | spec 009 (issue 331) |
| **Couleurs et épaisseurs des poignées** `editor.chart.handle_x` `editor.chart.handle_shaft_radius` `editor.chart.handle_reach` | choisir couleur, épaisseur, opacité et taille de chaque partie | charte | personne | oui | couleurs, épaisseur et portée ; il manque l'opacité et la taille de chaque partie | spec 009 (issue 331) |
| **Poignées visibles** | montrer ou cacher toutes les poignées | oui | personne | oui | tout | spec 009 (issue 331) |
| **Verrou des objets** | empêcher le déplacement des objets par erreur | non | personne | oui | tout | spec 009 (issue 331) |
| **Taille des points de courbe** | choisir la taille des points d'une courbe et de ses poignées | 1 | personne | oui | tout | (issue 331) |
| **Épaisseur des courbes** | choisir l'épaisseur du trait des courbes de la scène | 1 | personne | oui | tout | (issue 331) |
| **Taille des icônes de scène** | choisir la taille des icônes de lumière, de son et de caméra | 1 | personne | oui | tout | spec 009 (issue 331) |
| **Aimanter les tangentes d'une courbe** | garder les deux côtés d'un point alignés | oui | personne | oui | tout | (issue 331) |
| **Avec lumière** | montrer l'image complète | oui | personne | oui | code présent selon l'issue ; tout le réglage : pas de mode de vue sans lumière à opposer | spec 009 (issue 331) |
| **Sans lumière** | montrer la couleur propre des matières | à la demande | personne | oui | tout | spec 009 (issue 331) |
| **Densité de texture** | comparer la densité demandée et la densité posée | à la demande | personne | oui | tout | (issue 331) |
| **Couleur choisie par une règle** | colorer les objets selon une propriété ou une valeur commune | à la demande | personne | oui | tout | (issue 331) |
| **Couleur au hasard** | donner une couleur à chaque triangle, groupe ou objet | à la demande | personne | oui | tout | (issue 331) |
| **Pâte grise, rayures et faces** | contrôler une forme avec une pâte, des rayures ou la couleur du côté | à la demande | personne | oui | tout | (issue 331) |
| **Canaux de l'image** | montrer rouge, vert, bleu ou transparence, seuls ou ensemble | tous | personne | oui | tout | (issue 331) |
| **Liste rapide des modes** | choisir les modes que la touche de changement parcourt | quatre modes | personne | oui | tout | (issue 331) |
| **Coupe d'une vue plate** | choisir la distance proche et lointaine d'une vue sans perspective | auto | personne | oui | tout | (issue 331) |
| **Distance de dépôt dans le vide** | choisir où se pose un objet lâché devant rien | 10 m | personne | oui | code présent selon l'issue ; tout le réglage : pas de dépôt d'objet dans la vue | spec 009 (issue 331) |
| **Matière créée depuis une image déposée** | choisir la matière et l'entrée remplies par l'image | matière simple | projet | oui | tout | (issue 331) |
| **Avertir d'un objet hors du monde** | prévenir quand un objet est posé loin de la scène | oui | personne | oui | tout | (issue 331) |
| **Nom gardé au collage** | garder le nom de l'objet copié | non | personne | oui | tout | spec 009 (issue 331) |
| **Références contrôlées à la suppression** | prévenir quand un autre objet emploie l'objet supprimé | oui | personne | oui | tout | spec 009 (issue 331) |
| **Valeurs gardées au remplacement** | garder les valeurs et la taille de l'objet remplacé | oui | personne | oui | tout | (issue 331) |
| **Volume du son de l'éditeur** | choisir le volume des sons joués par l'éditeur | 100 % | personne | oui | tout | (issue 331) |
| **Dossier des images de l'éditeur** | choisir où vont les images prises dans l'éditeur | dossier du projet | personne | oui | code présent selon l'issue ; tout le réglage : `editor.capture` rend l'image à qui la demande ; aucune n'est écrite dans un dossier | (issue 331) |
| **Détail bloqué entre les vues** | montrer partout le niveau de détail de la vue principale | non | personne | oui | tout | (issue 331) |
| **Scène courante rappelée** | montrer dans la vue où va un objet neuf | oui | personne | oui | tout | (issue 331) |
| **Formes d'essai pour les matières** | choisir les formes proposées pour voir une matière | cinq formes | personne | oui | tout | (issue 331) |
| **Couleurs de l'écran dans la vue** | appliquer une conversion de couleurs à la vue, par vue | aucune | personne | oui | tout | (issue 331) |
| **Flou calculé dans la vue** | montrer le flou d'objectif précis dans l'éditeur | non | personne | oui | tout | (issue 331) |
| **Objets isolés** | montrer seulement les objets choisis | à la touche | personne | oui | tout | (issue 331) |
| **Grille** | montrer la grille, toujours ou sous les objets | montrée | personne | oui | montrer ou cacher : `editor.chart.floor_shown` ; il manque « toujours visible », devant les objets | spec 009 (issue 331) |
| **Grille de points** | montrer les points de l'écran à fort zoom | non | personne | oui | tout | (issue 331) |
| **Guides** | montrer, bloquer et garder des lignes de repère | oui | personne | oui | tout | (issue 331) |
| **Fond de la vue** | choisir un fond uni, un damier ou une matière | charte | personne | oui | tout | (issue 331) |
| **Image de calque** | montrer une image par-dessus la vue, avec son opacité et son étirement | aucune | personne | oui | tout | (issue 331) |
| **Aides par-dessus la vue** | montrer boîtes, contours de formes et cadre de caméra | oui | personne | oui | tout | (issue 331) |
| **Taille d'écran simulée** | montrer la vue à une taille fixe, avec ou sans proportions bloquées | éteinte | personne | oui | tout | (issue 331) |
| **Remise à zéro d'un objet** | choisir ce que remet à zéro la commande : place, angle ou taille | tout | personne | oui | tout | (issue 331) |
| **Plateau tournant** | faire tourner l'objet et choisir la vitesse | arrêté | personne | oui | tout | (issue 331) |
| **Relief et axes des surfaces** | montrer normales, tangentes et dépliage | non | personne | oui | tout | (issue 331) |
| **Boîte et sol de l'aperçu** | choisir la boîte employée et poser le sol sous l'objet | auto | personne | oui | tout | (issue 331) |
| **Informations de l'aperçu** | cacher, résumer ou détailler les mesures de l'objet | résumé | personne | oui | tout | (issue 331) |
| **Vues de contrôle d'un import** | montrer transparence, contours, fils ou une matière par objet | matière d'origine | personne | oui | tout | (issue 331) |
| **Réglages gardés par sorte d'éditeur** | garder les aides et la caméra de chaque éditeur de contenu | oui | personne | oui | tout | spec 009 (issue 331) |
| **Signets de caméra** | garder des positions de caméra dans la scène et choisir leur nombre | 10 | scène | oui | tout | spec 009 (issue 331) |
| **Signet de départ** | ouvrir le projet sur un signet choisi | aucun | personne | oui | tout | (issue 331) |
| **Signets classés** | ranger les signets par catégorie, favoris et récents | oui | personne | oui | tout | (issue 331) |
| **Outil de mesure** | choisir l'unité de l'outil de mesure | mètre | personne | oui | tout | spec 009 (issue 331) |
| **Roues de couleur** | montrer roues de force et de contraste, et choisir le sens des curseurs | toutes | personne | oui | tout | (issue 331) |
| **Cases du sol en modélisation** | choisir la taille des cases pendant la modélisation | 0,5 m | personne | oui | tout | (issue 331) |
| **Outil actif au départ** | choisir l'outil allumé à l'ouverture : choisir, déplacer, tourner ou mettre à l'échelle | choisir | personne | oui | outils présents, outil de départ fixe | spec 009 (issue 331) |
| **Courbure des liens d'un graphe** | choisir la forme des liens entre deux boîtes | douce | personne | oui | tout | (issue 331) |

### Éditeur, filtres d'affichage de la vue

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Textes et images de la scène** | montrer ou cacher textes, images plates et vidéos posés dans la scène | montrés | personne | oui | tout | (issue 332) |
| **Zones et volumes montrés** | montrer ou cacher les zones et volumes | cachés | personne | oui | tout | (issue 332) |
| **Icônes** | montrer ou cacher les icônes de lumière, de son et de caméra | montrées | personne | oui | tout | spec 009 (issue 332) |
| **Courbes** | montrer ou cacher les courbes de la scène | montrées | personne | oui | tout | (issue 332) |
| **Caméras et leur champ** | montrer ou cacher les caméras et leur pyramide de vue | montrées | personne | oui | tout | (issue 332) |
| **Pivot et outils** | montrer ou cacher le pivot et les poignées | montrés | personne | oui | poignées dessinées sans interrupteur | spec 009 (issue 332) |
| **Scènes imbriquées en cours d'édition** | griser ce qui est hors de la scène éditée | oui | personne | oui | tout | (issue 332) |
| **Image du jeu ou de l'éditeur** | choisir l'ensemble de filtres de départ | éditeur | personne | oui | tout | (issue 332) |
| **Portée des vibrations** | montrer la portée des vibrations de manette | cachée | personne | oui | tout | (issue 332) |
| **Transparence de découpe** | appliquer les découpes de l'image finale | oui | personne | oui | tout | (issue 332) |
| **Filtre lié à un mode de vue** | allumer le filtre quand son mode de vue est choisi | automatique | personne | oui | tout | spec 009, 014 (issue 332) |
| **Ensembles de filtres nommés** | enregistrer un ensemble de filtres et le rappeler | aucun | personne | oui | tout | (issue 332) |
| **Remise au départ** | remettre tous les filtres d'une vue d'un geste | à la demande | personne | oui | tout | (issue 332) |

### Éditeur, préférences

**But (issue 333), à prouver par un essai** : La personne règle l'éditeur à sa main : départ, enregistrement, aspect, unités et charge de la machine. Chaque choix se remet au défaut d'un geste.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Enregistrement automatique** | allumer ou éteindre l'enregistrement tout seul | allumé | personne | oui | code présent selon l'issue ; tout le réglage : une copie s'écrit seulement à un arrêt forcé par un signal ; aucun enregistrement automatique | spec 009 (issue 333) |
| **Intervalle d'enregistrement** | choisir le temps entre deux enregistrements | 10 min | personne | oui | code présent selon l'issue ; tout le réglage : pas d'enregistrement à intervalle ; la ligne montrée est un exemple | spec 009 (issue 333) |
| **Attente après un geste** | attendre la fin d'un geste avant d'enregistrer | 15 s | personne | oui | code présent selon l'issue ; tout le réglage : pas d'enregistrement à intervalle | spec 009 (issue 333) |
| **Avertissement avant l'enregistrement** | prévenir quelques secondes avant, avec un bouton pour remettre | 10 s | personne | oui | code présent selon l'issue ; tout le réglage : pas d'enregistrement à intervalle | spec 009 (issue 333) |
| **Ce qui est enregistré seul** | choisir scènes, contenus ou les deux | les deux | personne | oui | code présent selon l'issue ; tout le réglage : pas d'enregistrement à intervalle | spec 009 (issue 333) |
| **Endroit de l'enregistrement automatique** | écrire une copie à part, ou le vrai fichier | copie à part | personne | oui | code présent selon l'issue ; tout le réglage : pas d'enregistrement à intervalle | spec 009 (issue 333) |
| **Copie du projet entier** | faire une copie du projet à un intervalle, dans une limite de place | éteinte | personne | oui | tout | (issue 333) |
| **Documents rouverts** | rouvrir les documents ouverts à la fermeture : toujours, jamais ou demander | toujours | personne | oui | documents présents, réouverture non réglable | spec 009 (issue 333) |
| **Documents rouverts après une panne** | demander avant de rouvrir ce qui était ouvert | demander | personne | oui | tout | (issue 333) |
| **Scène ouverte au départ** | ouvrir la dernière scène, une scène choisie ou rien | dernière | personne | oui | `editor.scene_file.open_at_start` ouvre une scène choisie ; vide, `Scenes/Main.scene.toml` du projet, sinon la scène d'exemple ; il manque « dernière » et « rien » | spec 009 (issue 333) |
| **Taille et place de la fenêtre** | garder ou non la taille, la place et l'agrandissement | gardés | personne | oui | taille et agrandissement au choix (`editor.window.*`) ; la place n'est pas gardée | spec 009 (issue 333) |
| **Paquets ajoutés au premier départ** | ajouter des contenus choisis à un projet neuf | aucun | projet | oui | tout | (issue 333) |
| **Place d'un document ouvert** | onglet, fenêtre neuve, fenêtre principale ou dernière place | fenêtre principale | personne | oui | fenêtres détachées présentes, sans choix par défaut | spec 009 (issue 333) |
| **Accord avant de fermer** | demander un accord avant de fermer l'éditeur | non | personne | oui | `editor.scene_file.ask_on_close` demande pour une scène changée ; il manque la question pour l'éditeur seul (une question neuve, en 15 langues, sur trois chemins de fermeture) | spec 009 (issue 333) |
| **Ordre du changement d'onglet** | suivre l'ordre des onglets, ou le dernier employé | dernier employé | personne | oui | onglets présents, ordre fixe | spec 009 (issue 333) |
| **Couleur des onglets** | teinter l'onglet selon la sorte de contenu | non | personne | oui | teintes présentes (`editor.chart.tint_*`), pas de choix pour l'onglet | spec 009 (issue 333) |
| **Nom long coupé au milieu** | couper un nom trop long au milieu, ou à la fin | à la fin | personne | oui | coupe présente (`Cut`), choix fixe | spec 009 (issue 333) |
| **Outil de comparaison de textes** | choisir le programme qui compare deux textes | aucun | personne | oui | tout | (issue 333) |
| **Avertir d'un contenu pas entièrement chargé** | demander avant de le charger | oui | personne | oui | tout | (issue 333) |
| **Thème** | choisir, copier et partager un thème complet | sombre | personne | oui | `editor.look.theme` et les couleurs existent ; pas de copie de thème | spec 009 (issue 333) |
| **Couleur de sélection secondaire** | choisir les autres couleurs de contour, par usage | charte | personne | oui | `controls.look.accent` et suivants ; pas une couleur par usage | spec 009 (issue 333) |
| **Partie cachée d'un objet choisi** | régler sa trame, sa taille et sa clarté | trame légère | personne | oui | tout | spec 009 (issue 333) |
| **Couleur des aides de la vue** | choisir la couleur des textes et aides par-dessus la vue | charte | personne | oui | couleurs de la charte, pas une couleur propre aux aides | spec 009 (issue 333) |
| **Marque du projet** | montrer le nom et la couleur du projet dans la fenêtre | oui | projet, personne | oui | code présent selon l'issue ; tout le réglage : pas de marque de projet | voir demande 328 (issue 333) |
| **Couleur d'une propriété** | donner une couleur aux objets selon la valeur d'une propriété | aucune | projet | oui | tout | (issue 333) |
| **Barre d'outils personnelle** | ajouter, retirer et ordonner les boutons d'une barre | barre livrée | personne | oui | code présent selon l'issue ; tout le réglage : barres fixes | spec 009 (issue 333) |
| **Commandes épinglées** | garder des commandes sous la main, par panneau | aucune | personne | oui | tout | (issue 333) |
| **Recherche dans un menu** | montrer un champ de recherche au-delà d'un nombre de lignes | 10 lignes | personne | oui | code présent selon l'issue ; tout le réglage : pas de recherche dans un menu | spec 009 (issue 333) |
| **Menus de projet et de lancement** | montrer ou cacher ces menus | montrés | personne | oui | menus présents, toujours montrés | (issue 333) |
| **Taille de la fenêtre de choix** | agrandir la fenêtre qui propose des contenus | 1 | personne | oui | largeur en charte (`editor.chart.panel_window_*`), pas d'échelle propre | spec 009 (issue 333) |
| **Disposition des panneaux** | enregistrer, nommer et rappeler une disposition | livrée | personne | oui | code présent selon l'issue ; tout le réglage : pas de disposition nommée ; seule la remise à l'origine existe (`editor.layout.restore`) | spec 009 (issue 333) |
| **Finesse de l'interface** | suivre la densité de l'écran | oui | personne | oui | suit toujours l'écran ; `editor.zoom` agrandit | (issue 333) |
| **Grille du graphe** | montrer la grille, choisir son pas, ses couleurs et son fond | montrée | personne | oui | tout | (issue 333) |
| **Liens du graphe** | choisir l'épaisseur, la courbure et la tolérance de clic des liens | moyenne | personne | oui | tout | (issue 333) |
| **Boîtes du graphe** | choisir la forme des prises et les marges | moyennes | personne | oui | tout | (issue 333) |
| **Prises sans lien** | montrer toutes les prises, ou cacher les vides | toutes | personne | oui | tout | (issue 333) |
| **Couper un lien** | choisir l'aspect du trait qui coupe des liens | rouge | personne | oui | tout | (issue 333) |
| **Souris dans le graphe** | choisir le bouton qui glisse la vue, sa précision et son élan | droit | personne | oui | tout | (issue 333) |
| **Menu au clic dans le vide** | ouvrir la liste des boîtes au clic dans le vide | oui | personne | oui | tout | (issue 333) |
| **Commentaires du graphe** | choisir s'ils entraînent leur contenu et restent lisibles de loin | oui | personne | oui | tout | (issue 333) |
| **Unités montrées** | montrer l'unité à côté de chaque nombre | oui | personne, projet | oui | unités présentes, toujours montrées | spec 009 (issue 333) |
| **Unité de longueur** | choisir une unité, ou laisser l'éditeur choisir selon la taille | mètre | personne, projet | oui | unités présentes, choix fixe | spec 009 (issue 333) |
| **Unité de masse** | choisir l'unité de masse | kilogramme | personne, projet | oui | tout | spec 009 (issue 333) |
| **Unité de temps** | choisir l'unité de temps | seconde | personne, projet | oui | tout | spec 009 (issue 333) |
| **Unité d'angle** | choisir degré ou radian | degré | personne, projet | oui | degrés toujours | spec 009 (issue 333) |
| **Unité de vitesse** | choisir l'unité de vitesse, et de vitesse de rotation | mètre par seconde | personne, projet | oui | tout | spec 009 (issue 333) |
| **Unité d'accélération** | choisir l'unité d'accélération | mètre par seconde carrée | personne, projet | oui | tout | spec 009 (issue 333) |
| **Unité de température** | choisir Celsius, Kelvin ou Fahrenheit | Celsius | personne, projet | oui | tout | spec 009 (issue 333) |
| **Unités de force, de couple et d'impulsion** | choisir ces trois unités | newton | personne, projet | oui | tout | spec 009 (issue 333) |
| **Correction des couleurs** | corriger les couleurs pour une personne qui les distingue mal | éteinte | personne | oui | tout | spec 009 (issue 333) |
| **Sorte de vision** | choisir la sorte de difficulté | aucune | personne | oui | tout | spec 009 (issue 333) |
| **Force de la correction** | choisir la force de la correction | 3 sur 10 | personne | oui | tout | spec 009 (issue 333) |
| **Aperçu de cette vision** | montrer l'éditeur comme cette personne le voit | éteint | personne | oui | tout | spec 009 (issue 333) |
| **Noms lisibles** | montrer un nom en langage simple, ou le nom du code | lisible | personne | oui | tout | spec 009 (issue 333) |
| **Réglages rares ouverts** | montrer toujours la partie « avancé » | non | personne | oui | tout ; la fenêtre ne cache aucune ligne : la spec refuse la partie « avancé » de l'issue 330 (partie 001, § 11). Ce réglage ne sert que si elle existe un jour | spec 009 (issue 333) |
| **Propriétés cachées** | montrer les propriétés cachées, aussi pendant l'essai | non | personne | oui | tout | spec 009 (issue 333) |
| **Propriétés favorites** | montrer les propriétés favorites en haut | oui | personne | oui | tout | spec 009 (issue 333) |
| **Panneau par sorte d'objet** | garder les sections ouvertes et les filtres pour chaque sorte | oui | personne | oui | plis présents, non gardés par sorte d'objet | spec 009 (issue 333) |
| **Écriture en masse** | prévenir au-delà d'un nombre de valeurs collées | 20 | personne | oui | tout | (issue 333) |
| **Taille relative** | écrire la taille comme un facteur, ou une valeur | facteur | personne | oui | tout | (issue 333) |
| **Arbre de la scène** | choisir ses colonnes, son tri et ses filtres, pour chaque arbre | livrés | personne | oui | arbre présent, colonnes fixes | spec 009 (issue 333) |
| **Mémoire de l'annulation** `editor.history.depth` | choisir la mémoire et le nombre de pas gardés | auto | personne | oui | nombre de pas réglable ; il manque la mémoire dans l'éditeur | spec 009 (issue 333) |
| **Détail de l'historique** | montrer ce que contient chaque pas | non | personne | oui | code présent selon l'issue ; tout le réglage : pas de détail d'un pas | (issue 333) |
| **Objets récents** | garder les derniers objets créés sous la main | 20 | personne | oui | code présent selon l'issue ; tout le réglage : pas de liste d'objets récents | (issue 333) |
| **Place dans le menu de création** | choisir l'ordre et la classe créée par chaque entrée | livrés | projet | oui | tout | (issue 333) |
| **Modèles de scène neuve** | choisir les scènes proposées à la création | trois modèles | projet | oui | code présent selon l'issue ; tout le réglage : les modèles proposés sont des exemples | spec 009 (issue 333) |
| **Points d'une courbe de scène** | choisir la sorte de point, la boucle et l'axe bloqué | courbe | personne | oui | tout | (issue 333) |
| **Raccourcis** | changer, importer et exporter chaque raccourci, et voir les doublons | livrés | personne | oui | raccourcis changeables (`editor.shortcut.set`) ; pas d'import ni d'export | spec 009, 016 ; voir demande 280 (issue 333) |
| **Noms des touches de manette** | montrer les noms d'une marque de manette | celle branchée | personne | oui | tout | (issue 333) |
| **Sol, grille et décor de l'aperçu** | montrer ou cacher chacun | montrés | personne | oui | tout | (issue 333) |
| **Vue partielle en courbes** | montrer un tableau de valeurs en courbes | tableau | personne | oui | tout | (issue 333) |
| **Liens vers l'aide** | montrer un lien d'aide et choisir son adresse et sa langue | oui | personne | oui | tout | (issue 333) |
| **Avis de réglage conseillé** | montrer ou taire les avis sur la machine, le cache et les cartes | montrés | personne | oui | tout | (issue 333) |
| **Identifiants montrés** | montrer les identifiants internes dans les bulles | non | personne | oui | identifiants présents, non montrés | (issue 333) |
| **Vues ralenties pendant un geste** | ralentir les vues pendant un geste dans l'interface | oui | personne | oui | code présent selon l'issue ; tout le réglage : pas de ralentissement des vues | spec 009 (issue 333) |
| **Vues ralenties à distance** | arrêter le temps réel sur un écran distant | oui | personne | oui | tout | (issue 333) |
| **Panneaux de contrôle de l'éditeur** | montrer activité, blocages et pannes | cachés | personne | oui | tout | (issue 333) |
| **Mesures envoyées** | envoyer des mesures de vitesse, avec accord | non | personne | oui | tout | (issue 333) |
| **Façon d'essayer** | choisir vue, fenêtre, programme séparé, téléphone, casque, simulation ou caméra actuelle | vue | personne | oui | tout | spec 009 (issue 333) |
| **Projets et dossiers récents** `editor.recent_projects_most` | choisir le nombre de projets gardés et leurs dossiers | 20 | application | oui | le nombre est réglable (16 aujourd'hui, 20 exigé) ; il manque les dossiers | voir demande 328 (issue 333) |
| **Chemins longs** | permettre les chemins longs sous Windows | oui | projet | oui | tout | (issue 333) |
| **Reliefs collés aux os** | dessiner les points d'attache dans la vue du jeu | non | personne | oui | tout | (issue 333) |
| **Éditeur, valeurs avancées** | ouvrir chaque choix d'affichage et de vitesse dans une partie avancée | livrées | personne | oui | les choix sont dans la fenêtre des réglages, par page ; aucune partie « avancée » ne les sépare | spec 009 (issue 333) |
| **Aide à la recherche par le sens** | chercher un contenu par une phrase, sur cette machine | éteinte | personne | oui | tout | (issue 333) |

### Éditeur, contenus du projet

**But (issue 334), à prouver par un essai** : La personne choisit ce que montre le navigateur et comment les fichiers se nomment. Elle choisit aussi quand un fichier source se relit.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Dossiers montrés** | montrer ou cacher les dossiers dans la liste | montrés | personne | oui | code présent selon l'issue ; tout le réglage : l'explorateur montre des exemples | spec 009 (issue 334) |
| **Dossiers vides** | montrer ou cacher les dossiers vides | montrés | personne | oui | tout | spec 009 (issue 334) |
| **Contenus livrés avec le moteur** | montrer ou cacher ces dossiers | cachés | personne | oui | tout | spec 009 (issue 334) |
| **Contenus des extensions** | montrer ces dossiers et choisir leur nom | montrés | personne | oui | tout | spec 009 (issue 334) |
| **Dossiers personnels** | montrer les dossiers des autres personnes | cachés | personne | oui | tout | (issue 334) |
| **Dossiers de traduction** | montrer les contenus propres à une langue | cachés | personne | oui | tout | (issue 334) |
| **Dossiers de code** | montrer le code du projet dans la liste | non | personne | oui | tout | (issue 334) |
| **Favoris** | épingler dossiers et contenus, seul ou pour tout le projet | aucun | personne, projet | oui | code présent selon l'issue ; tout le réglage : l'explorateur montre des exemples | spec 009 (issue 334) |
| **Collections** | ranger des contenus dans des listes, les cacher ou les partager | aucune | personne, projet | oui | code présent selon l'issue ; tout le réglage : collections créées sans contenu réel ; borne : `editor.collections_most` | spec 009 (issue 334) |
| **Contenus cachés ou anciens** | montrer les contenus cachés et ceux à remplacer | non | personne | oui | tout | (issue 334) |
| **Classes internes** | montrer les types réservés au moteur, et choisir leur liste | non | personne, projet | oui | tout | (issue 334) |
| **Grille, liste ou colonnes** | choisir la présentation | grille | personne | oui | grille ou liste, gardée d'une ouverture à l'autre ; il manque la présentation en colonnes | spec 009 (issue 334) |
| **Colonnes** | choisir les colonnes montrées et leur ordre | livrées | personne | oui | colonnes fixes, largeurs réglables (`editor.chart.file_column_*`) | spec 009 (issue 334) |
| **Miniatures vivantes** | animer les miniatures : jamais, au survol ou toujours | au survol | personne | oui | tout | spec 009, 018 (issue 334) |
| **Vue des miniatures de scène** | choisir l'angle, la lumière et la présence d'une miniature de scène | oui | projet | oui | tout | (issue 334) |
| **Miniatures par sorte** | choisir comment se dessine la miniature de chaque sorte | livrée | projet | oui | tout | (issue 334) |
| **Bulles détaillées** | montrer toujours les bulles entières | non | personne | oui | tout | (issue 334) |
| **Séparations du panneau** | garder les largeurs et les zones ouvertes | gardées | personne | oui | largeurs des zones et panneaux ouverts gardés dans `layout.txt` ; il manque la séparation interne du panneau des fichiers | spec 009 (issue 334) |
| **Navigateur verrouillé** | ouvrir ailleurs quand un navigateur est verrouillé | non | personne | oui | tout | (issue 334) |
| **Sauter en tapant** | montrer les lettres tapées pour sauter à un nom | oui | personne | oui | tout | (issue 334) |
| **Palette d'objets** | garder une palette avec ses scènes récentes et ses favoris | aucune | personne | oui | tout | (issue 334) |
| **Avertir avant de charger beaucoup** | demander au-delà d'un nombre de contenus chargés | 20 | personne | oui | tout | (issue 334) |
| **Recherche dans les sous-dossiers** | chercher aussi dans les sous-dossiers | oui | personne | oui | code présent selon l'issue ; tout le réglage : pas de recherche dans les vrais dossiers | spec 009 (issue 334) |
| **Champs cherchés** | chercher aussi dans la sorte, le chemin et les collections | sorte | personne | oui | tout | spec 009 (issue 334) |
| **Filtres gardés** | garder, nommer et partager des filtres | aucun | personne | oui | code présent selon l'issue ; tout le réglage : pas de filtre nommé | spec 009 (issue 334) |
| **Filtres écrits** | employer clés et valeurs dans la recherche | oui | personne | oui | tout | (issue 334) |
| **Recherche dans les contenus** | lire l'intérieur des contenus pour les trouver | oui | personne | oui | tout | (issue 334) |
| **Travail de la recherche en fond** | choisir sa part de machine et ce qu'elle signale | réduite | personne | oui | tout | (issue 334) |
| **Dossiers ignorés par la recherche** | choisir ces dossiers et la place de l'index | aucun | personne, projet | oui | tout | (issue 334) |
| **Recherche par le sens** | trouver un contenu par une phrase | éteinte | personne | oui | tout | (issue 334) |
| **Service de la recherche par le sens** | choisir le modèle, son adresse et sa clé, gardée hors du projet | local | personne | oui | tout | (issue 334) |
| **Finesse de la recherche par le sens** | choisir la taille de l'index, le mélange des résultats et le seuil | auto | personne | oui | tout | (issue 334) |
| **Étiquettes sur les contenus** | créer des étiquettes par sorte et choisir leur ordre | aucune | projet, personne | oui | tout | (issue 334) |
| **Contenus préparés selon l'étiquette** | garder un navigateur par étiquette | aucun | personne | oui | tout | (issue 334) |
| **Script dans le navigateur** | montrer le menu de script dans le navigateur | non | personne | oui | tout | (issue 334) |
| **Décors nommés** | créer des décors, seul ou pour tout le projet, et choisir le décor actif | trois décors | personne, projet | oui | tout | (issue 334) |
| **Image de ciel du décor** | choisir l'image, sa rotation et sa force | studio | personne, projet | oui | tout | (issue 334) |
| **Soleil du décor** | choisir sa force, sa couleur et sa direction | doux | personne, projet | oui | tout | (issue 334) |
| **Sol et ciel du décor** | montrer le sol, le ciel et la grille | montrés | personne, projet | oui | tout | (issue 334) |

### Essai du jeu dans l'éditeur

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Taille de la fenêtre d'essai** | choisir largeur et hauteur | 1280 × 720 | personne | oui | tout | spec 009 (issue 335) |
| **Place de la fenêtre d'essai** | choisir la place, ou centrer | centrée | personne | oui | tout | spec 009 (issue 335) |
| **Fenêtre d'essai devant** | garder la fenêtre d'essai devant les autres | non | personne | oui | tout | spec 009 (issue 335) |
| **Éditeur réduit pendant l'essai** | réduire l'éditeur pour laisser la machine au jeu | non | personne | oui | tout | spec 009 (issue 335) |
| **Tailles d'écran proposées** | choisir la liste : ordinateurs, écrans, téléphones, tablettes, téléviseurs | livrée | personne, projet | oui | tout | spec 009 (issue 335) |
| **Appareil simulé** | prendre la taille, le sens et la densité d'un appareil | aucun | personne | oui | tout | (issue 335) |
| **Bords cachés simulés** | simuler l'encoche et les marges d'un téléviseur | 1 | personne | oui | tout | (issue 335) |
| **Lieu de départ** | partir du départ de la scène, ou de la caméra actuelle | départ de la scène | personne | oui | tout | spec 009 (issue 335) |
| **Prise de la souris** | donner la souris au jeu dès le départ, ou au clic | au clic | personne | oui | le curseur sait se verrouiller (`locked`, par `window.set`) ; il manque le réglage et l'essai du jeu dans l'éditeur | spec 009 (issue 335) |
| **Rappel pour rendre la souris** | montrer comment reprendre la souris, et où | en haut | personne | oui | tout | (issue 335) |
| **Raccourcis de l'éditeur gardés** | laisser les raccourcis actifs pendant l'essai | non | personne | oui | code présent selon l'issue ; tout le réglage : pas d'essai du jeu dans l'éditeur | spec 009 (issue 335) |
| **Options passées au jeu** | ajouter des options au jeu essayé | aucune | personne | oui | tout | (issue 335) |
| **Essai gardé après les essais automatiques** | laisser le jeu ouvert à la fin | non | personne | oui | tout | (issue 335) |
| **Partage de l'image sur un appareil** | envoyer l'image de l'essai à un téléphone | non | personne | oui | tout | (issue 335) |
| **Essai par une commande** | lancer, arrêter et lire un essai par commande, avec tous ces choix | permis | personne | oui | tout | spec 009 (issue 335) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Exceptions de scènes modèles** | remplacer une scène modèle de l'éditeur | aucune | projet | oui | tout | (issue 338) |

### Code du jeu, modules, scripts et IA

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Modèles de projet** | choisir contenus, textes remplacés, variantes et image d'un modèle | livrés | projet | oui | code présent selon l'issue ; tout le réglage : un seul modèle de projet | spec 362 (issue 339) |
| **Programme pour écrire le code** | choisir le programme ouvert par l'éditeur | détecté | personne | oui | tout | spec 009 (issue 339) |
| **Terminal intégré** | choisir programme, police, couleurs, historique et commandes de départ | celui du système | personne | oui | tout | (issue 339) |
| **Aide dans l'éditeur** | choisir les adresses d'aide et leur recherche | site du projet | personne, projet | oui | tout | (issue 339) |
| **Scripts d'outils** | allumer les scripts de l'éditeur et choisir ceux du départ | éteints | projet, personne | oui | tout | (issue 339) |
| **Bibliothèques des scripts** | choisir leur source, leur contrôle et un travail sans réseau | contrôlées | projet | oui | tout | (issue 339) |
| **Scripts lancés à distance** | permettre un autre programme et choisir adresse et port | non | personne | oui | tout | (issue 339) |
| **Fenêtre des variantes** | garder les tailles du panneau des variantes | gardées | personne | oui | tout | (issue 339) |
| **Vues ajoutées par un module** | choisir le code de leur jeu d'aperçu | aucun | projet | oui | tout | (issue 339) |
| **Arbres d'objets ajoutés** | déclarer d'autres arbres dans l'éditeur | aucun | projet | oui | tout | (issue 339) |
| **Scripts d'outils, valeurs avancées** | choisir départ, contrôle et mise au point | auto | personne | oui | tout | (issue 339) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Scène ouverte au lancement** `editor.scene_file.open_at_start` | ouvrir une scène ou un projet donné | celle du projet | personne | non : lu au lancement | options `--scene` et `--project` ; sans option, la scène d'exemple | spec 009 (issue 340) |
| **Départ des scripts d'outils** | allumer, refuser ou rendre strictes les erreurs | ceux du projet | personne | non : lu au lancement | tout | (issue 340) |
| **Essai du jeu dans l'éditeur au lancement** | lancer un essai dès l'ouverture | non | personne | non : lu au lancement | tout | spec 009 (issue 340) |

### Rendu, lumière et image

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Arêtes cachées au loin** | cacher les arêtes trop petites | 5 points | personne | oui | tout | spec 009 (issue 341) |

### Textures et matières

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Couches montrées** | montrer rouge, vert, bleu, transparence ou sans couleur | toutes | personne | oui | tout | (issue 343) |
| **Fond de la vue de texture** | choisir couleur ou damier, et leurs couleurs | damier | personne | oui | tout | (issue 343) |
| **Lecture des points** | montrer les points nets, ou lissés | réglage de la texture | personne | oui | tout | (issue 343) |
| **Zoom de la texture** | adapter, remplir ou taille réelle | adapter | personne | oui | tout | (issue 343) |
| **Bord de la texture** | montrer un bord et choisir sa couleur | non | personne | oui | tout | (issue 343) |
| **Vue des textures de ciel et de volume** | choisir la mise à plat | à plat | personne | oui | tout | (issue 343) |
| **Peinture des textures et couleurs** | choisir ce que l'outil peint | couleurs | personne | oui | tout | (issue 343) |
| **Cases d'une image rangée** | montrer grille, mesures et collision, et choisir le bord ajouté | grille | personne | oui | tout | (issue 343) |
| **Couleur d'une matière choisie** | choisir la couleur qui marque la matière choisie | charte | personne | oui | code présent selon l'issue ; tout le réglage : pas de choix de matière dans la vue | spec 009 (issue 343) |

### Interface du jeu, sous-titres et langues

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Choix d'une couleur** | choisir roue ou cases, écriture et couleurs récentes | roue | personne | oui | roue présente (`controls.look.picker_*`) ; écriture et couleurs récentes fixes | spec 009 (issue 346) |
| **Raccourcis et gestes gardés** `editor.navigation.profile` | garder ceux de la personne et du projet | livrés | personne, projet | oui | gardés pour la personne ; il manque la portée projet | spec 009 (issue 346) |
| **Taille des tiroirs et onglets** | garder la taille et le bouton de fermeture | gardés | personne | oui | tailles gardées dans `layout.txt` ; il manque le choix du bouton de fermeture | spec 009 (issue 346) |
| **Langue de l'éditeur** | choisir la langue, et garder l'anglais pour les noms techniques | celle du système | personne | oui | tout | spec 009 (issue 346) |
| **Panneau des variantes préféré** | garder les propriétés choisies | gardées | personne | oui | tout | (issue 346) |
| **Repère par outil** | garder un repère propre à chaque outil | non | personne | oui | tout | (issue 346) |

### Particules, effets et images plates

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Axes d'un jeu à plat** | choisir les deux axes de l'image | largeur et hauteur | projet | oui | tout | (issue 349) |
| **Vue d'une image plate** | montrer bords, pivot, arêtes, attaches et noms | pivot | personne | oui | tout | (issue 349) |
| **Outils d'image plate** | choisir région, collision, dessin ou points | vue | personne | oui | tout | (issue 349) |
| **Outils d'une carte de cases** | choisir peindre, effacer, remplir, prendre ou terrain | peindre | personne | oui | tout | (issue 349) |
| **Fond et grilles des images plates** | choisir couleurs, grille et cases groupées | charte | personne | oui | tout | (issue 349) |

### Modélisation, peinture et outils de forme

**But (issue 361), à prouver par un essai** : La personne crée et corrige une forme sans quitter l'éditeur. Chaque outil garde ses réglages.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Famille d'outils ouverte** | choisir créer, choisir, former, déformer, sculpter, déplier ou cuire | créer | personne | oui | tout | (issue 361) |
| **Couleurs, ordre et favoris des outils** | choisir les trois | livrés | personne | oui | tout | (issue 361) |
| **Réglages d'outil gardés** | enregistrer, nommer et partager les réglages d'un outil | aucun | personne, projet | oui | tout | (issue 361) |
| **Outils écrits par le projet** | montrer les outils ajoutés par un module | montrés | projet | oui | tout | (issue 361) |
| **Motifs de pinceau** | choisir les motifs proposés | livrés | projet | oui | tout | (issue 361) |
| **Choix de points, arêtes et faces** | permettre, avec choix doux et faces du dessous | permis | personne | oui | tout | (issue 361) |
| **Couleurs du choix** | choisir couleurs au survol et au choix | charte | personne | oui | tout | (issue 361) |
| **Place d'un objet créé** | choisir dossier, sorte, nom et moment d'écriture | près de la scène | personne, projet | oui | tout | (issue 361) |
| **Rayons pendant la modélisation** | montrer rayons et ombres exactes pendant le geste | non | personne | oui | tout | (issue 361) |
| **Grille de modélisation** | choisir cases, échelle et nombre de traits | auto | personne | oui | tout | (issue 361) |
| **Peindre couleurs, poids ou textures** | choisir ce qui est peint | couleurs | personne | oui | tout | (issue 361) |
| **Pinceau de peinture** | choisir taille, force, bord et flux | moyens | personne | oui | tout | (issue 361) |
| **Couleurs montrées pendant la peinture** | montrer couleurs, une couche ou rien | couche peinte | personne | oui | tout | (issue 361) |
| **Outils de dépliage** | choisir couture, déplier, ranger, aligner ou densité | déplier | personne | oui | tout | (issue 361) |
| **Choix dans le dépliage** | choisir point, arête, triangle, île ou forme | île | personne | oui | tout | (issue 361) |
| **Vue du dépliage** | choisir fond et caméra | fond montré | personne | oui | tout | (issue 361) |
| **Aides d'un objet** | montrer arêtes, sommets, normales, pivot, boîte, attaches et grille | grille | personne | oui | tout | (issue 361) |
| **Dépliage et données ajoutées montrés** | montrer les deux | non | personne | oui | tout | (issue 361) |
| **Forme de l'aperçu d'un objet** | choisir libre, 16:9, 4:3 ou téléphone | libre | personne | oui | tout | (issue 361) |
| **Police du texte en relief** | choisir police, dossier, favoris et styles montrés | livrée | projet, personne | oui | tout | (issue 361) |
| **Mémoire du texte en relief** | réemployer les lettres et choisir leur durée | oui | projet | oui | tout | (issue 361) |
| **Modélisation, valeurs avancées** | choisir aperçu, choix, sculpture et bornes de taille | livrées | personne | oui | tout | (issue 361) |
| **Courbes posées dans la scène, valeurs avancées** | choisir points, tangentes et tracé | livrées | personne | oui | tout | (issue 361) |
