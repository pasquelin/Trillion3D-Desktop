# Trillion3D : les mires, et le compilateur d'assets pour les niveaux de détail

> **Notions, pas plafond (DEC-057).** Cette étude décrit Trillion3D, la cible de l'export web. Le moteur natif n'est pas tenu par elle : il vise plus haut, et on ne bride qu'à l'export. Les exigences `EX-#` de la partie 3 sont des propositions de l'agent lecteur, que l'architecte pèse (`docs/regles/11-trillion3d.md`). Elle répond à DEC-285 : le mainteneur veut un moteur optimisé dès le départ, vérifié par des mires, et demande de regarder celles de son site et le compilateur Rust du HLOD.

> **Lecture du 2026-12-02**, seule. Rien n'a été lancé : aucune commande sur Trillion3D, aucun banc, aucune compilation. Tout vient d'une lecture de fichiers un par un. Trillion3D bouge vite : les valeurs citées sont celles lues ce jour-là (T3D-11).

> **Chemins.** Aucun chemin absolu de la machine. `Motor/` = le dossier du moteur, `Editor/` = celui de l'éditeur, `Site/` = celui du site (un troisième dossier, trouvé : le moteur le nomme dans son banc et le site s'ouvre par `Site/README.md`). Les chemins sont donnés par rapport à ces dossiers, sous la forme `chemin:ligne`. Les lignes visées sont celles lues ce jour-là.

> **Légende.** `[non lu]` = pas ouvert par cette lecture. `[à vérifier]` = déduit, ou lu en partie, ou contradictoire entre deux fichiers. « Reprise » = fait établi par notre étude `trillion3d-geometrie-et-lod.md` (lecture du 2026-11-16) et non relu ici ; chaque fois, l'étude est nommée. Les trois classes de provenance sont celles de cette étude : 1 repris du moteur étudié, 2 origine à établir, 3 du mainteneur.

> **Mot du métier.** Ce que le mainteneur appelle une « mire », le moteur web l'appelle *chart*, et son site l'écrit « Mires » en français et « Test charts » en anglais (`Site/docs/LEARNING_PORTAL.md:67`). Dans cette étude, « mire » traduit *chart* ; « mire dure » traduit *hard chart*.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-les-mires-du-moteur-web.md](112-etudes-trillion3d-mires-et-niveaux-de-detail-les-mires-du-moteur-web.md) | 137 | 1. Les mires du moteur web … 1.8 Ce que le moteur dit de sa propre cadence (mises en garde) |
| [02-2-le-compilateur-d-assets-en-rust-et.md](113-etudes-trillion3d-mires-et-niveaux-de-detail-le-compilateur-d-assets-en-rust-et.md) | 188 | 2. Le compilateur d'assets en Rust et les niveaux de détail … 3.e Ce qui vient de l'app de référence : ne se reprend pas (T3D-10) |
| [03-4-propositions-et-questions.md](114-etudes-trillion3d-mires-et-niveaux-de-detail-propositions-et-questions.md) | 52 | 4. Propositions et questions |
