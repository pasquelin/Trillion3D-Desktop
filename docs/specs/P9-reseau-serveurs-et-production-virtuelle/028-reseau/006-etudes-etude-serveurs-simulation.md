# Étude : le serveur de simulation et le protocole des services en ligne (P9)

Étude de recherche et développement (DEC-140), écrite le 2026-12-05 par l'agent de recherche.
Elle sert le design `serveurs.md` (P9), `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/010-reseau-sommaire-et-validation.md` (P9) et le projet Trillion3D Server
(DEC-137). Lecture seule, sans code : rien n'a été compilé, mesuré ni lancé. **Aucun chiffre
ci-dessous n'est une mesure de notre moteur** : ce sont des valeurs publiées par des tiers, avec
leur matériel quand il est connu, ou des calculs d'hypothèse dits comme tels.

**Ce que cette étude ajoute.** `docs/specs/P9-reseau-serveurs-et-production-virtuelle/028-reseau/002-etudes-etude-multijoueur.md` (2026-11-18) a posé le modèle (serveur qui
fait foi, canaux, services autour) et gardé beaucoup de points « non vérifié ». Cette étude ne la
refait pas : elle rouvre les sources, ajoute ce qui est paru en 2025 et 2026, chiffre ce qui peut
l'être (coût d'une partie par cœur, joueurs par canal, mise à l'échelle), cherche les brevets du
découpage en zones et de la reprise, et dit ce qui reste sans mesure publiée. Quand elle corrige
l'étude de 2026-11-18, elle le dit.

**Marques.** Chaque affirmation qui compte porte l'une de trois marques.

- **[source]** : lu dans une page ouverte pendant cette recherche (lien ou nom précis).
- **[inférence]** : mon raisonnement pour notre moteur. Ce n'est pas un fait.
- **[non vérifié]** : vu seulement dans un résumé de moteur de recherche, une page tierce ou
  commerciale, ou une page que je n'ai pas pu ouvrir. À rouvrir avant de s'en servir dans un design.

**Ce que la recherche a pu lire.** Une quarantaine de requêtes web et une vingtaine de pages
ouvertes. Trois pages n'ont pas pu être ouvertes (le blog technique de l'app de référence, deux erreurs 403 ; la
page technique de Riot sur les 128 images par seconde, erreur 504, remplacée par sa copie sur
riotgames.com ; le billet d'architecture de New World sur AWS, tronqué). Les mots techniques sont
expliqués la première fois. L'app de référence et les autres moteurs ne sont cités que pour comparer.
Aucune requête n'a contenu le nom du projet ni un détail du dépôt.

---

## Parties du document

Le texte de ce document est rangé en parties (texte intact, rien de retiré) ; ce fichier garde le titre, l'en-tête et la table des parties, une ligne chacune.

| Partie | Lignes | Contenu |
|---|---|---|
| [01-en-dix-lignes.md](007-etudes-etude-serveurs-simulation-en-dix-lignes.md) | 501 | En dix lignes … 3. Ce qui fera de nous les meilleurs |
| [02-4-ce-que-les-designs-deja-ecrits-doi.md](008-etudes-etude-serveurs-simulation-ce-que-les-designs-deja-ecrits-doi.md) | 183 | 4. Ce que les designs déjà écrits doivent prévoir dès maintenant … Annexe : sources principales (dates) |
