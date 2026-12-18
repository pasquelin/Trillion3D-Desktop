# Étude — Le moteur au-delà du jeu : cinéma, industrie, production virtuelle, réalité virtuelle

> Étude de recherche et développement (DEC-140, DEC-177). Écrite le 2026-11-18 par l'agent de
> recherche. Elle ne contient ni design, ni spec, ni code. Elle dit ce que se fait de mieux, ce
> que P1 doit prévoir tout de suite, et où le reste se range dans le plan.

**Marques.** Chaque affirmation porte une marque : **source** (page ou texte lu, avec sa date
quand on la connaît), **inférence** (mon raisonnement pour notre moteur) ou **non vérifié**
(résumé, mémoire, page non lue). Aucun chiffre de cette étude n'est une mesure de notre moteur.
Les chiffres sur nos designs viennent des designs eux-mêmes (cités par section).

**Limite de la recherche.** L'outil a accepté une vingtaine de recherches puis a refusé les
suivantes (budget partagé épuisé). Pour la fin, j'ai lu directement des pages que je savais
trouver (documentation d'OpenUSD, d'OpenXR, d'OpenColorIO, d'OpenEXR, de NDI, d'OpenTrackIO, de
l'Intel Media Transport Library) et, quand même cela manquait, je l'écris « non vérifié ». Les
brevets en particulier sont **peu couverts** : voir la section 6.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-que-le-mainteneur-a-decide-et-l.md](013-etudes-etude-usages-hors-jeu-ce-que-le-mainteneur-a-decide-et-l.md) | 437 | 1. Ce que le mainteneur a décidé, et la question … 8. Par plateforme |
| [02-9-ce-que-p1-doit-prevoir-maintenant.md](014-etudes-etude-usages-hors-jeu-ce-que-p1-doit-prevoir-maintenant.md) | 201 | 9. Ce que P1 doit prévoir maintenant, design par design … 14. Ce qui n'est pas vérifié |
