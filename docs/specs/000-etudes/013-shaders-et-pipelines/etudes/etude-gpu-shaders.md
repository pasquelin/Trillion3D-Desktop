# Étude de la couche GPU, des shaders et du render graph (état de l'art au 18 novembre 2026)

Étude de recherche et développement (DEC-140, DEC-150, vague 2). Elle sert d'entrée à P2 (couche GPU,
render graph, shaders et pipelines, présentation) et à P3 (renderer). Elle complète
`docs/specs/000-etudes/014-renderer-scene-et-culling/etudes/etude-rendu.md`, qui traite la lumière, la géométrie et le ciel : ici, on
regarde en dessous, la couche qui parle aux cartes graphiques. Specs couvertes : `docs/specs/000-etudes/010-gpu/etude-reference.md`,
`docs/specs/000-etudes/013-shaders-et-pipelines/etude-reference.md`, `docs/specs/000-etudes/012-render-graph/etude-reference.md`, plus le cas de plusieurs GPU dans
une machine.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-comment-lire-ce-document.md](etude-gpu-shaders/01-comment-lire-ce-document.md) | 73 | Comment lire ce document … 1.2 La question |
| [02-2-l-etat-de-l-art-technique-par-tech.md](etude-gpu-shaders/02-2-l-etat-de-l-art-technique-par-tech.md) | 390 | 2. L'état de l'art, technique par technique … 2.7 Compilation de shaders et de pipelines |
| [03-2-8-plusieurs-gpu-dans-une-machine.md](etude-gpu-shaders/03-2-8-plusieurs-gpu-dans-une-machine.md) | 190 | 2.8 Plusieurs GPU dans une machine … 2.13 Brevets et licences de technique |
| [04-3-ce-qui-fera-de-nous-les-meilleurs.md](etude-gpu-shaders/04-3-ce-qui-fera-de-nous-les-meilleurs.md) | 168 | 3. Ce qui fera de nous les meilleurs … Sources (consultées le 18 novembre 2026, sauf mention) |
