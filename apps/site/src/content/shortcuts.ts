export type Shortcut = { keys: string[]; action: string; scope: 'Navigation' | 'Messages' | 'Voix' | 'Affichage' | 'Bureau Windows' | 'Jeux de dessin' };

export const SHORTCUTS: Shortcut[] = [
	{ keys: ['Ctrl', 'K'], action: 'Palette : aller à un salon, un serveur ou un message privé', scope: 'Navigation' },
	{ keys: ['Ctrl', 'F'], action: 'Rechercher dans les messages du serveur ouvert', scope: 'Navigation' },
	{ keys: ['Ctrl', 'I'], action: 'Ouvrir ou fermer la boîte de réception', scope: 'Navigation' },
	{ keys: ['?'], action: 'Aide des raccourcis, hors d’un champ de saisie', scope: 'Navigation' },
	{ keys: ['Ctrl', '/'], action: 'Aide des raccourcis, même depuis un champ', scope: 'Navigation' },
	{ keys: ['Échap'], action: 'Fermer la fenêtre ouverte ; sinon marquer le salon comme lu', scope: 'Navigation' },
	{ keys: ['Tab'], action: 'Élément suivant ; Maj+Tab pour le précédent', scope: 'Navigation' },
	{ keys: ['Menu'], action: 'Ouvrir le menu contextuel de l’élément qui a le focus', scope: 'Navigation' },
	{ keys: ['Entrée'], action: 'Envoyer le message ; enregistrer une modification', scope: 'Messages' },
	{ keys: ['Maj', 'Entrée'], action: 'Aller à la ligne', scope: 'Messages' },
	{ keys: ['↑'], action: 'Composeur vide : modifier votre dernier message du salon', scope: 'Messages' },
	{ keys: ['@'], action: 'Mentionner un membre ou un rôle', scope: 'Messages' },
	{ keys: ['#'], action: 'Citer un salon', scope: 'Messages' },
	{ keys: ['Ctrl', 'Maj', 'M'], action: 'Pendant un appel : couper ou rétablir le micro', scope: 'Voix' },
	{ keys: ['Ctrl', 'Maj', 'D'], action: 'Pendant un appel : activer ou lever la sourdine', scope: 'Voix' },
	{ keys: ['²'], action: 'Appuyer-pour-parler : maintenir pour parler (touche par défaut, modifiable)', scope: 'Voix' },
	{ keys: ['Ctrl', 'Maj', 'F12'], action: 'Mode sans échec : couper tout le CSS personnalisé', scope: 'Affichage' },
	{ keys: ['←', '→'], action: 'Visionneuse : image précédente, image suivante', scope: 'Affichage' },
	{ keys: ['+', '−', '0'], action: 'Visionneuse : zoomer, dézoomer, revenir à 100 %', scope: 'Affichage' },
	{ keys: ['Ctrl', 'Maj', 'M'], action: 'Dans tout Windows, pendant un appel : couper ou rétablir le micro', scope: 'Bureau Windows' },
	{ keys: ['B'], action: 'Pinceau', scope: 'Jeux de dessin' },
	{ keys: ['E'], action: 'Gomme', scope: 'Jeux de dessin' },
	{ keys: ['Ctrl', 'Z'], action: 'Annuler le dernier trait', scope: 'Jeux de dessin' },
	{ keys: ['Ctrl', 'Y'], action: 'Rétablir le trait annulé', scope: 'Jeux de dessin' },
	{ keys: ['[', ']'], action: 'Réduire ou augmenter l’épaisseur', scope: 'Jeux de dessin' }
];
