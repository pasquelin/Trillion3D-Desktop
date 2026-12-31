# presentation — 13.4 Questions pour le mainteneur … 13.5 Questions pour le lecteur de specs (partie 3/4)
Index : [presentation.md](011-presentation-sommaire-et-validation.md)

**Les questions de `010-carte-graphique/001-gpu-sommaire-et-validation.md` dont ce design dépend** (posées par son ancien texte `002-ce-que-la-premiere-partie-de-metal-pont-l1` (archive) ; **tranchées par
le mainteneur le 2026-11-29, DEC-252, toutes par l'option (a)**, et portées à `010-carte-graphique/001-gpu-sommaire-et-validation.md` par son
ancien texte `007-ce-que-le-contrat-des-modules-donne-au-module-des-entrees` (archive) ; ce design s'y accorde par son ancien texte `002-l-accord-avec-les-retouches-de-gpu-md-sur-le-puits-du-lien` (archive)) :
- **question 10** (tvOS et visionOS) : **tvOS 18 et visionOS 2 entrent au plancher** des systèmes
  d'Apple. Ce design y prend le chemin d'iOS (§3.5), sauf la fenêtre, que winit 0.30.13 n'y porte
  pas (W8, écart au §13.1) ; la voie du casque d'Apple a ainsi une couche graphique où s'ouvrir
  (§3.17, « Le casque d'Apple ») ; sa question 8 (le casque) est tranchée de son côté (DEC-251) ;
- **question 11** (une vue qui héberge déjà une couche) : la limite est acceptée (§3.6) ; rien ne
  change ici ;
- **question 12** (une ressource neuve qui montre une image neutre pendant une image) : le délai
  d'une image est gardé ; ce design n'en dépend que par la demande d'image qui suit (§3.12, règle
  de regroupement).

