# 302 — `entrees-L2`

- **Famille** : P2
- **État** : PAS FAIT
- **Ce que c'est** : — ; contrat des modules : l'heure au point de service : ctx.clock() (001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive)

## La ligne du plan, telle qu'écrite

Source : `docs/specs/P2-fenetre-carte-graphique-et-affichage/000-presentation-du-chantier/002-table-des-lots.md`

- **Lot** : `entrees-L2`
- **Design** : `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` §14 (carte et échantillonnage)
- **Fichiers accordés en plus de la ligne du design** : — ; **contrat des modules** : l'heure au point de service : `ctx.clock()` (`001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` l'ancien texte `024-la-facade-coupee-en-deux-lots-l7a-et-l7b` (archive) point 134, `011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees` (archive) point 2), que `core-L6` donne ; ne dépend de rien d'autre pour elle ; **remis par `fenetre-L1`** (`011-affichage-a-l-ecran-et-latence/011-presentation-sommaire-et-validation.md` l'ancien texte `022-ce-que-le-code-de-fenetre-l1-a-demande-et-que-le-design` (archive) point 5) : la table des éléments (`PhysicalKey`, boutons par position) prend les codes des enregistrements de la fenêtre (une touche porte son usage de la page clavier de HID, 0x04 à 0xE7, table `USAGES` de `src/winit_backend.rs` ; le bouton de souris n porte `0x100 + n`, `MOUSE_BUTTON_FIRST_CODE` de `src/translate.rs`, sous les 512 codes d'une case `BUTTON_CODES`), ou `translate.rs` suit la sienne, par l'amendement qui l'écrira
- **État** : **pas lancé** : attend `entrees-L1`, `frame-accroche-entrees`, `commandes-puits-actions`

## Réglages obligatoires

Le mainteneur a demandé ces réglages. Sa décision du 30 décembre 2026 : chaque réglage dont la fonction n'est pas finie entre dans la spec de sa fonction. Le lot qui code la fonction livre aussi ses réglages.

- Chaque ligne est une exigence. Le défaut écrit ici fait foi, même si le code en a un autre aujourd'hui.
- Chaque réglage suit la règle 10 : un nom stable, un type, une unité, des bornes, une aide, un essai. L'éditeur, le terminal et une IA le changent.
- « À chaud : oui » vient de REG-7. Un réglage qui ne peut pas l'être écrit sa raison dans cette ligne.
- Un nom de réglage dans la première colonne existe déjà, dans une spec ou dans le code. La ligne le complète : aucun second réglage ne se crée.
- « auto » veut dire que le moteur choisit et que la personne garde le dernier mot.

### Essai du jeu dans l'éditeur

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Souris qui imite le doigt** | envoyer un toucher à la place d'un clic | non | personne | oui | tout | spec 302 (issue 335) |
| **Entrées simulées** | choisir la règle d'attribution et la voie de lecture des manettes | celle du jeu | personne | oui | tout | spec 302 (issue 335) |

### Projet, départ et fenêtre du jeu

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Temps ralenti et entrées** | compter les appuis en temps du jeu, ou en temps réel | temps réel | projet | oui | tout | spec 302 (issue 338) |
| **Services du système** | choisir le service d'avis, de manette et de lancement | système | plateforme | oui | tout | spec 302 (issue 338) |

### Options de lancement

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Entrées au lancement** | couper manette, doigt ou souris relative | allumées | personne | non : lu au lancement | code présent selon l'issue ; tout le réglage : pas de coupure par sorte d'appareil | spec 302 (issue 340) |

### Clavier, souris, manettes et écran tactile

**But (issue 345), à prouver par un essai** : Le joueur joue avec l'appareil de son choix et change chaque touche. Le projet donne des choix sûrs au départ.

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Actions et touches du jeu** | lier chaque action à des touches | aucune | projet | oui | code présent selon l'issue ; tout le réglage : pas de couche d'actions | spec 302, 011 (issue 345) |
| **Changement des touches par le joueur** | permettre, garder et remettre au défaut | permis | projet, personne | oui | code présent selon l'issue ; tout le réglage : pas de couche d'actions | spec 302 (issue 345) |
| **Groupes de touches selon la situation** | choisir le groupe actif : à pied, au volant, menu | un groupe | projet | oui | code présent selon l'issue ; tout le réglage : pas de couche d'actions | spec 302 (issue 345) |
| **Action retirée ou renommée** | prévenir quand une ancienne action sert encore | oui | projet | oui | tout | spec 302 (issue 345) |
| **Commandes à la voix** | lier des phrases à des actions | aucune | projet | oui | tout | (issue 345) |
| **Classes d'entrée du projet** | remplacer le code qui lit les entrées | livré | projet | oui | tout | spec 302 (issue 345) |
| **Entrées dans l'éditeur** | essayer les actions sans lancer le jeu, et les écrire au journal | non | personne | oui | tout | (issue 345) |
| **Temps d'un appui bref** | choisir la durée la plus longue | 0,2 s | projet | oui | tout | spec 302, 011 (issue 345) |
| **Temps d'un appui long** | choisir la durée, et un seul envoi ou plusieurs | 1 s | projet | oui | tout | spec 302, 011 (issue 345) |
| **Double appui** | choisir le temps entre deux appuis et leur nombre | 0,25 s | projet | oui | tout | spec 302, 016 (issue 345) |
| **Appui répété** | choisir le premier délai, le rythme et la limite | 0,5 s puis 0,1 s | projet | oui | tout | spec 302 (issue 345) |
| **Seuil de déclenchement** | choisir la force qui compte comme un appui | 0,5 | projet | oui | tout | spec 302 (issue 345) |
| **Suite de touches** | choisir l'ordre, le temps permis et ce qui l'annule | aucune | projet | oui | tout | spec 302 (issue 345) |
| **Vitesse de la souris du joueur** | choisir la vitesse, par axe | 1 | personne | oui | tout | spec 302, 011 (issue 345) |
| **Axe inversé** | inverser haut et bas, ou gauche et droite | non | personne | oui | tout | spec 302 (issue 345) |
| **Lissage de la souris** | adoucir le mouvement et choisir la force | non | projet, personne | oui | tout | spec 302, 011 (issue 345) |
| **Vitesse selon le zoom** | ralentir la souris quand le champ se réduit | oui | projet | oui | tout | spec 302 (issue 345) |
| **Gestes du pavé** | reconnaître pincement et glissement | non | projet | oui | tout | spec 302, 011 (issue 345) |
| **Commandes à l'écran** | montrer sticks et boutons, toujours ou au toucher | au toucher | projet | oui | tout | spec 302 (issue 345) |
| **Doigt imité par la souris** | envoyer un toucher quand la souris clique | non | projet | oui | tout | spec 302 (issue 345) |
| **Correction du texte tapé** | permettre la correction et choisir langues et appareils exclus | oui | projet, plateforme | oui | tout | (issue 345) |
| **Retour visuel du toucher** | montrer l'effet du système sous le doigt | non | projet | oui | tout | (issue 345) |
| **Entrées, valeurs avancées** `input.max_event_rate_hz` `input.report_interval_ms` | choisir regroupement, filtre et délai | livrées | projet, personne | oui | il manque le filtre | spec 302 (issue 345) |
| **Clavier et écran tactile du système, valeurs avancées** | choisir clavier, gestes et appuis | auto | projet, plateforme | oui | tout | (issue 345) |

### Téléphones, consoles et ordinateurs

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Clavier du téléphone** | choisir le clavier du système ou celui posé sur le jeu | système | projet, plateforme | oui | tout | (issue 359) |
| **Touches rémanentes** | éteindre les raccourcis d'aide pendant le jeu, puis les remettre | oui | personne, projet | oui | tout | (issue 359) |

### Débogage et mesure

| Réglage | Choix ou bornes | Défaut | Portée | À chaud | Ce qui manque | Origine |
|---|---|---|---|---|---|---|
| **Touches de débogage** | lier une touche à une commande, en essai seulement | aucune | projet, personne | oui | tout | spec 302 (issue 364) |

## Rapport

(à écrire à la fusion : relecture complète, conformité, `tools/check.sh`)
