# editeur-reglages — 9. Surface de commande … Dans l'éditeur
Index : [001-editeur-reglages-sommaire-et-validation.md](001-editeur-reglages-sommaire-et-validation.md)

## 9. Surface de commande

La fenêtre n'a **aucune commande à elle pour écrire un réglage** : les deux commandes d'aujourd'hui
(`preview.setting.set`, `preview.setting.clear`, nommées `editor.setting.*` au pas 2 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`)
disparaissent au lot L1, qui fait appeler à la fenêtre les seules `setting.*` dans la cible choisie (demande
E, versée dans `editeur.md` §9). Ce qu'elle appelle :

| Commande ou requête | Arguments | Résultat | Effet | Destructrice ? | Événements émis |
|---------------------|-----------|----------|-------|:---:|-----------------|
| `editor.settings.open` (existe ; tous ses arguments au pas 2 d'`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, une seule extension) | `page?`, `search?`, `name?` (ouvrir sur cette ligne) | — | ouvre la fenêtre ou la ramène devant ; dès L4, `page` nomme une page tirée du schéma | non | — |
| `editor.settings.close` (existe) | — | — | ferme (comme OK, `docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md` A1.2 F) | non | — |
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
| `editor.dev_tools.repository` (décision intégrée 6, point 5, brouillon ; construction `dev-tools` seulement) | chemin ou `auto` | `auto` : un mot du réglage, comme `dev.check.shell` ; le fournisseur `dev` applique la règle, jamais le registre : le premier dossier au-dessus du programme de l'éditeur qui tient l'outillage du dépôt (un `Cargo.toml` à côté de `xtask/Cargo.toml`) ; raisonnement : un éditeur construit dans le dépôt ou dans un de ses arbres de travail trouve le sien | **bornes** : `auto`, ou un chemin absolu d'un octet à la longueur d'un chemin du moteur, sans caractère de contrôle ; **vérifié par le fournisseur, hors des bornes** : le dossier existe et tient l'outillage | octets | globale ; sources Global, fichier du joueur, séance (la famille `editor.*`) ; **`admin`** : il choisit où un programme est lancé ; un agent l'écrit après l'accord d'une personne | relu à chaque naissance du fil du transport et à chaque `command.provider.enable` (« Réessayer ») | — |
| `editor.dev_tools.call_wait_ms` (décision intégrée 6, point 4, brouillon ; construction `dev-tools` seulement) | entier, ms | 600 000 ; raisonnement : le premier appel après un changement de l'outillage le reconstruit, ce qui prend des minutes sur une machine chargée ; `to_measure` : `bench/editeur-reglages`, scénario « outillage, premier appel » (L10), son p99 avec la marge que sa fiche justifie | 1 000 à la plus longue échéance de la crate du transport (`LONGEST_CALL_WAIT`, 3 600 000), qu'il ne peut pas dépasser | ms | globale ; sources Global, fichier du joueur, séance | à l'appel suivant | — |
| `editor.dev_tools.queue_capacity` (décision intégrée 6, point 4, brouillon ; construction `dev-tools` seulement) | entier | 64 ; raisonnement : la page a trente-trois lignes, chacune au plus un essai à blanc en vol, plus ses lectures ; le double laisse la place à un agent qui appelle en même temps ; `to_measure` : `bench/editeur-reglages`, scénario « outillage, appel » (L10), la plus longue liste d'attente vue sous une rafale d'un agent ; au-delà, `command.busy` | 1 à 4 096 | appels | globale ; sources Global, fichier du joueur, séance | relu à chaque naissance du fil du transport et à chaque `command.provider.enable` | — |
| `editor.dev_tools.stopped_look_ms` (décision intégrée 6, point 6, brouillon ; construction `dev-tools` seulement) | entier, ms | 100 ; raisonnement : un gel ne vient que du dehors et dure le temps d'une main (un `SIGSTOP` puis un `SIGCONT`) ; une pause courte ne prend presque rien à un cœur pendant le gel, et la fin d'un enfant dégelé se voit en moins d'un dixième de seconde ; sans gel, cette pause n'existe pas | 10 à 10 000 ; le minimum garde un enfant gelé longtemps de faire tourner le fil d'attente à vide | ms | globale ; sources Global, fichier du joueur, séance | à la prochaine pause | — |
| `editor.dev_tools.error_tail_bytes` (décision intégrée 6, point 4, brouillon ; construction `dev-tools` seulement) | entier, octets | 4 096 ; raisonnement : la fin d'une erreur de compilation, une cinquantaine de lignes de quatre-vingts caractères, assez pour dire pourquoi l'outil n'a pas été construit, sans faire d'une réponse un journal | 0 à 65 536 | octets | globale ; sources Global, fichier du joueur, séance | à l'appel suivant | — |
| `editor.dev_tools.event_line_bytes` (`core.md` amendement [`072-le-transport-d-un-fournisseur-de-commandes-par-processus`](../../P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/amendements/072-le-transport-d-un-fournisseur-de-commandes-par-processus.md), point 14, brouillon, décision de l'agent qui conduit, DEC-090 ; construction `dev-tools` seulement ; ligne ajoutée, les autres inchangées) | entier, octets | 4 096 ; raisonnement : la plus longue ligne d'événement de l'outillage porte un sujet et une demi-douzaine de champs nombres (`dev.check.step_done step=3 steps=12 passed=1 milliseconds=9`, moins de 200 octets) ; vingt fois cette longueur garde un champ texte à venir sans couper ; `to_measure` : `bench/editeur-reglages`, scénario « outillage, appel » (L10), la plus longue ligne d'événement vue | 256 à 65 536 (`EVENT_LINE_BYTES_LEAST` et `EVENT_LINE_BYTES_MOST` de la crate du transport) ; en bas, une ligne d'aujourd'hui avec sa marge ; en haut, une ligne d'événement n'est pas un document, et le tampon, fait une fois par transport, reste petit ; une ligne plus longue n'est pas passée à la page, son début va à la fin gardée | octets | globale ; sources Global, fichier du joueur, séance | relu à chaque naissance du fil du transport et à chaque `command.provider.enable` | — |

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
| les quatre cibles | Global, Ce projet, Essai, Cette scène | elles nomment des sources de `reglages.md` §3.4 (Global par la demande A), dont le nombre et l'ordre sont une constante de ce design-là |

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
faits des composants de la liste (`editeur.md` §3.5). Se demandent à l'agent des composants, jamais dessinés
sur place (DEC-265) : **l'unité** derrière un nombre et un curseur (`NumberSpec`, curseur) ; **dans
`SettingLine`**, la place d'une marque de niveau après le nom, d'une seconde ligne en petit pour le nom
technique, et d'un glyphe (le cadenas) ; **une étiquette** qui ne se joue pas (le `Chip` est un bouton de
filtre). Ils sont le lot L2b (§14).

