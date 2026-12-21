# Étude : le multijoueur par défaut, du réseau de jeu aux serveurs à grande échelle

Lecture seule, sans code. Rien n'a été compilé, mesuré ni lancé : tout chiffre de performance
ci-dessous est une hypothèse de calcul ou une valeur publiée par un tiers, jamais une mesure de
notre moteur. Cette étude sert d'entrée à `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` (P9), à `serveurs.md` (P9), au projet
Trillion3D Server, et aux amendements des sept designs de P1 que demande DEC-136.

Elle fusionne deux recherches faites le 2026-11-18 : l'une sur les techniques de réseau de jeu
et leur état de l'art, l'autre sur l'implémentation en Rust, le transport, la sécurité, la
création d'un serveur et le pair à pair. Les recoupements sont fusionnés ; les contradictions
sont dites à l'endroit où elles apparaissent.

**Marques.** Chaque affirmation qui compte porte l'une de trois marques.

- **[source]** : un fait lu dans une source citée (lien, nom de la présentation ou de la
  documentation).
- **[inférence]** : un raisonnement de l'auteur de l'étude pour notre moteur. Ce n'est pas un
  fait.
- **[non vérifié]** : un fait connu d'une source publique mais non rouvert pendant la recherche,
  un chiffre de presse ou de résumé tiers, ou un point que personne n'a pu confirmer. À contrôler
  avant de s'en servir dans un design. Quand l'origine est « de mémoire », elle est dite.

Les mots techniques sont expliqués la première fois qu'ils apparaissent. L'app de référence et les autres
moteurs ne sont cités que pour comparer (règles du dépôt) ; rien de ce qui est proposé ne porte
un nom de l'app de référence.

Les noms de crates, de commandes, de réglages et de rôles proposés ici (`t3dd_wire`,
`t3dd_server`, `frame.role`, `net.*`, `server.*`) sont des propositions pour les designs : ils
ne s'imposent pas.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-en-dix-lignes.md](003-etudes-etude-multijoueur-en-dix-lignes.md) | 211 | En dix lignes … 6. Déterminisme |
| [02-7-transport-securite-web.md](004-etudes-etude-multijoueur-transport-securite-web.md) | 286 | 7. Transport, sécurité, web … 9.5 Trillion3D Server et le protocole commun |
| [03-10-pair-a-pair-ce-qu-il-permet-ou-no.md](005-etudes-etude-multijoueur-pair-a-pair-ce-qu-il-permet-ou-no.md) | 123 | 10. Pair à pair : ce qu'il permet ou non … 15. Ce qui n'est pas vérifié |
| [04-16-mise-a-jour-du-2026-12-18.md](009-etudes-etude-reseau-mise-a-jour-du-2026-12-18.md) | 329 | 16. Mise à jour du 2026-12-18 : faits nouveaux, cinq techniques qui battent l'app de référence, brevets (revendication 1), bancs publiés, questions Q-26 à Q-30 |
