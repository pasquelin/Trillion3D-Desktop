# commandes — 9. Surface de commande … Dans l'éditeur (partie 5/5)
Index : [commandes.md](001-commandes-sommaire-et-validation.md)

### Dans l'éditeur

Sans objet en P1 : l'éditeur arrive en P3b (DEC-063). Ce que ce design lui impose : toute
action de l'interface est une `CommandRef` (§3.10) ; la grisure lit la disponibilité ; la
confirmation humaine passe par une boîte de dialogue qui appelle `confirmation.approve`.
Un panneau de console des commandes et un panneau de journal se conçoivent dans
`docs/specs/P3-rendu-3d-editeur-et-personnages/009-editeur/009-editeur-sommaire-et-validation.md`, comme la fenêtre des modules voulue par le mainteneur (DEC-110), dont chaque
geste est déjà une commande (§3.2.2), et le choix de la sortie « test » ou « production »
à la préparation d'un jeu livré (DEC-113, §3.2.3).

