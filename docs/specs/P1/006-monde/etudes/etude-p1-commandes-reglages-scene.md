# Étude : commandes, réglages et document de scène, avant de coder P1

Étude de recherche et développement (DEC-140), écrite le 2026-11-18. Elle ne contient ni design, ni spec, ni code.

**Marques.** Chaque affirmation porte une marque :

- **source** : lue dans le dépôt ou sur une page web citée (liens en partie 9) ;
- **inférence** : mon raisonnement pour notre moteur, à contester ;
- **non vérifié** : vu dans un résumé, une page inaccessible, ou de mémoire.

**Dates.** Les pages de documentation sont des pages vivantes, consultées le 2026-11-18 ; les sources datées le disent. Les numéros de version des bibliothèques viennent de l'API publique de crates.io, lue le 2026-11-18.

**Chiffres.** Aucun chiffre ici n'est une mesure de cette étude ni de notre moteur. Les chiffres du banc `prep-scene-formats` sont ceux du dépôt (machine de référence, commit `6515a8d`) ; je ne les ai pas refaits. Les chiffres de `rust_serialization_benchmark` viennent d'une machine virtuelle Intel Xeon 6975P-C à 4 coeurs virtuels (page mise à jour le 2026-11-05, compilateur nocturne 1.101.0 du 2026-11-04) : ils ne disent rien de notre machine.

**Vie privée.** Aucune requête web de cette étude ne contenait le nom du mainteneur, du projet ni un détail du dépôt : seuls des sujets techniques ont été cherchés.

**Ce que l'étude ne fait pas.** Les trois designs (`commandes.md`, `reglages.md`, `scene.md`) sont en cours de correction par un architecte ; je les ai lus, je n'y ai rien écrit. Ils font 48 000, 45 000 et 50 000 mots : je les ai lus par leurs plans, leurs tableaux « État de l'art », leurs sections de pile, de bancs et de questions, et en cherchant des mots précis. Une partie du détail m'a échappé (partie 7).

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-que-le-mainteneur-a-decide-et-l.md](etude-p1-commandes-reglages-scene/01-1-ce-que-le-mainteneur-a-decide-et-l.md) | 239 | 1. Ce que le mainteneur a décidé, et la question que l'étude tranche … 3.3 Ce qui reste un pari |
| [02-4-ce-que-les-designs-doivent-prevoir.md](etude-p1-commandes-reglages-scene/02-4-ce-que-les-designs-doivent-prevoir.md) | 213 | 4. Ce que les designs doivent prévoir dès maintenant … 10. Questions pour le mainteneur |
