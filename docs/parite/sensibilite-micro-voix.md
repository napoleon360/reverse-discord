# Parité — sensibilité du micro et détection de la voix (voix basse)

Référence relevée avant de choisir la correction du 28 décembre 2026 (voix basse parfois pas captée), fiche rédigée en même temps que le code. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison).

## Sources consultées

- Modes d’entrée vocale : `https://support.discord.com/hc/en-us/articles/211376518-Voice-Input-Modes-101-Push-to-Talk-Voice-Activated` (détection de la voix, sensibilité automatique ou curseur, appuyer pour parler). La page refuse la lecture automatique (erreur 403) : elle a été lue par les extraits du moteur de recherche. La valeur de départ de la sensibilité automatique n’y est pas écrite.
- Dépannage voix et vidéo : `https://support.discord.com/hc/en-us/articles/360045138471-Discord-Voice-and-Video-Troubleshooting-Guide` (volume du micro du système, test du micro), mêmes conditions de lecture.
- Permissions : `https://docs.discord.com/developers/topics/permissions` (`USE_VAD`, « Allows for using voice-activity-detection in a voice channel »).

## Points d’entrée et réglages

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1 | Choix entre « Voice Activity » et « Push to Talk » dans Voix & Vidéo | profil « Personnalisés », interrupteur « Appuyer-pour-parler » ; sans lui, détection de la voix | identique, dans une autre présentation |
| 2 | « Automatically determine input sensitivity » | profil « Isolement de la voix », celui de départ : sensibilité automatique, sans rien à régler ; profil « Personnalisés » : interrupteur « Détection automatique de la sensibilité » | adapté à rcord : trois profils au lieu d’un seul écran |
| 3 | Curseur de sensibilité quand l’automatique est éteint, à placer entre la voix la plus basse et le bruit | « Sensibilité manuelle » de 0 à 20 %, avec la jauge en direct | identique |
| 4 | Conseil de passer au curseur quand le volume de la voix varie beaucoup ou que des fins de phrase sont coupées | la sensibilité automatique suit le bruit de la pièce et non la voix : une voix qui baisse après une phrase normale est bien mieux captée, le curseur reste proposé | adapté à rcord |
| 5 | Délai de la détection de la voix (« 200 ms ») | le micro reste ouvert 300 ms après la parole dans « Isolement de la voix », 180 ms dans « Personnalisés » | adapté à rcord |

## Règles de la détection du profil « Isolement de la voix »

Le profil « Personnalisés » garde ses propres règles, celles d’avant, avec un seuil réglé à la main comme avec l’interrupteur automatique.

| # | Règle | Valeur |
| --- | --- | --- |
| 6 | Un son au-dessus de l’ancien seuil fixe | ouvre le micro tout de suite, comme avant |
| 7 | Un son plus faible, au-dessus du bruit de la pièce | ouvre le micro s’il dure 60 ms : une syllabe passe, une frappe de clavier légère non |
| 8 | Bruit de la pièce | suivi en continu ; baisse tout de suite, monte de 2,6 dB par seconde au plus, n’apprend rien pendant que le micro est coupé ni d’un silence parfait (micro qui démarre, ou coupé par son propre bouton), repart de zéro quand le micro change |
| 9 | Seuil le plus haut du profil « Isolement de la voix » | l’ancien seuil fixe (2 %) : un son qui le dépassait ouvre toujours le micro |

## Permissions, limites, états

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 10 | Droit d’utiliser la détection de la voix dans un salon (`USE_VAD`) | aucun droit de ce nom : chacun choisit son mode | non fait : hors de cette correction |
| 11 | Réglages gardés | profil et interrupteurs sur l’appareil, seuil et appuyer-pour-parler dans le compte, comme avant | adapté à rcord |
| 12 | Personne qui a déjà choisi | mode, seuil, volume et touche inchangés ; un seuil réglé à la main ou l’appuyer-pour-parler gardent leur profil « Personnalisés ». L’interrupteur de réduction de bruit fait passer à « Personnalisés » : la détection automatique n’y est allumée que si aucun profil n’a jamais été choisi sur l’appareil et si le compte n’a ni seuil réglé à la main ni appuyer-pour-parler ; sinon l’interrupteur automatique reste où il était | sans équivalent |
| 13 | Micro absent, refusé, coupé, mise en sourdine | inchangé | identique |
| 14 | Contour « parle » autour de l’avatar | suit la même sensibilité que le micro : il s’allume pour une voix basse que le micro laisse passer | identique |
| 15 | Téléphone | même détection, mêmes profils | identique |

## Limites connues

- Une conversation, une télévision ou de la musique derrière vous, plus faibles que l’ancien seuil, passent plus facilement : rien ne les distingue d’une voix basse.
- Le micro n’a pas de mémoire du son qui précède l’ouverture : le tout début d’une phrase dite très bas peut manquer, environ un dixième de seconde dans les mesures, davantage dans le bruit.
- Un seuil manuel laissé à 2 % dans le profil « Personnalisés » est gardé : rien ne dit s’il a été choisi ou non. De même, qui a choisi « Isolement de la voix » ou « Studio » puis touche à la réduction de bruit retrouve son interrupteur automatique tel quel, éteint s’il ne l’a jamais allumé.
- Un bruit constant plus faible que l’ancien seuil qui commence pendant l’appel (ventilateur, douche) est envoyé quelques secondes, le temps d’être appris : 2 à 6 secondes selon sa force, par le calcul. L’ancien seuil ne l’envoyait pas.
- Un bruit faible et irrégulier (respiration près du micro, vaisselle, bureau) n’est pas appris : jusqu’à un quart du temps environ est envoyé dans les cas calculés, contre rien avant. La réduction de bruit l’atténue sans le supprimer.
