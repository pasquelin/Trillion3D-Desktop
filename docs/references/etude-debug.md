# Étude : le débogage pour les créateurs de jeux

Étude de recherche et développement (DEC-140), écrite le 2026-11-18. Elle ne contient ni design, ni spec, ni code.

**Marques.** Chaque affirmation porte une marque :

- **source** : lue dans le dépôt, ou sur une page web citée en fin d'étude ;
- **inférence** : mon raisonnement pour notre moteur, à contester ;
- **non vérifié** : vu dans un résumé, une page illisible, ou de mémoire. À contrôler avant d'en faire une règle.

**Dates.** Les pages de documentation des moteurs sont des pages « vivantes », sans date de publication lisible : elles ont toutes été consultées le 2026-11-18 et valent pour les versions courantes à cette date. Les sources datées le disent (rr 2014, présentation d'Insomniac 2012). **non vérifié** pour la version exacte de chaque page.

**Aucun chiffre de cette étude n'est une mesure de notre moteur.** Les chiffres cités viennent des sources nommées ; les budgets de la partie 3 sont des propositions à mesurer. Aucune commande de build, de banc ou de git n'a été lancée. Aucune requête web ne contenait le nom du mainteneur, du projet ni un détail du dépôt.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-1-ce-que-le-mainteneur-a-decide-et-l.md](etude-debug/01-1-ce-que-le-mainteneur-a-decide-et-l.md) | 305 | 1. Ce que le mainteneur a décidé, et la question que l'étude tranche … 4. Ce que les designs de P1 doivent prévoir dès maintenant |
| [02-5-ou-le-reste-se-range-dans-le-plan.md](etude-debug/02-5-ou-le-reste-se-range-dans-le-plan.md) | 103 | 5. Où le reste se range dans le plan … 9. Sources |
