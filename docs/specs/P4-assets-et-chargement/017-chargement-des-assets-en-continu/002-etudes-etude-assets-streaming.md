# Étude des assets, de la cuisson, de la compression et du streaming (état de l'art au 18 novembre 2026)

Étude de recherche et développement (DEC-140, DEC-150, vague 3), écrite avant les designs de P4.
Elle relit `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/001-etude-reference.md`, `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/001-etude-reference.md`,
`docs/specs/P10-rendu-avance/031-textures-virtuelles/001-etude-reference.md` et `docs/specs/P4-assets-et-chargement/000-presentation-du-chantier/001-chantier-assets.md` à la lumière de ce qui se fait de
mieux, et dit ce que `docs/specs/P4-assets-et-chargement/018-registre-et-preparation-des-assets/008-registre-et-cuisson-sommaire-et-validation.md` et `docs/specs/P4-assets-et-chargement/017-chargement-des-assets-en-continu/007-chargement-sommaire-et-validation.md` doivent prévoir dès maintenant. Elle
n'écrit ni design, ni spec, ni code. Elle ne refait pas `etude-rendu.md` (cuisson et
simplificateur, DEC-146) ni `docs/specs/P8-editeur-complet-export-web-et-ia/366-travail-en-equipe/001-etude-equipe.md` (identité des assets, DEC-145) : elle s'y appuie.

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-comment-lire-ce-document.md](003-etudes-etude-assets-streaming-comment-lire-ce-document.md) | 487 | Comment lire ce document … 4.2 Capacité, chemin, repli par technique |
| [02-5-ce-que-les-specs-et-designs-doiven.md](004-etudes-etude-assets-streaming-ce-que-les-specs-et-designs-doiven.md) | 237 | 5. Ce que les specs et designs doivent prévoir … Sources |
| [03-mise-a-jour-2026-12-18-lecture-disque-et-decompression.md](005-etudes-etude-assets-streaming-mise-a-jour-2026-12-18-lecture-disque-et-decompression.md) | 164 | Mise à jour du 18 décembre 2026 : corrections des parties 1 et 2 ; lecture disque (macOS, Windows, Linux, Android, `mmap`) ; décompression (DirectStorage 1.4, GPU, Oodle contre zstd, décodeurs Rust) |
| [04-battre-unreal-bancs-et-questions.md](006-etudes-etude-assets-streaming-battre-unreal-bancs-et-questions.md) | 121 | Streaming des jeux récents ; mémoire et pression ; sept techniques pour battre Unreal ; bancs ; non vérifié ; 4 questions ; sources S70 à S92 |

**Mise à jour du 2026-12-18.** Les parties 3 et 4 complètent les parties 1 et 2 (écrites le 18 novembre 2026) sans les remplacer. La table « Corrections » du §12 de la partie 3 liste ce qui est périmé dans les parties 1 et 2 (DirectStorage 1.4 sorti en version finale le 2026-12-01, io_uring sur Android confirmé bloqué, extension Vulkan de décompression, débits publiés).
