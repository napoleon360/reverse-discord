# Parité Discord — Correctifs J58-fix-c

Fiche de référence des correctifs de J58-fix-c (texte des notifications poussées, résumés et groupes, onglets des réactions, préréglages et Petit Bac, bilans d’échecs, écran de revue, noms d’ouvertures). Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`).

## Sources consultées

- `support.discord.com/hc/en-us/community/posts/360043485372-Spoiler-Notifications` (vu par les extraits de recherche le 15 décembre 2026) : sur iOS comme sur Android, la notification poussée de Discord affiche en clair le texte d’un spoiler, que le message masque pourtant ; des membres demandent un réglage pour l’éviter.
- `support.discord.com/hc/en-us/community/posts/360040189191-iOS-macOS-Markup-in-Notifications` (vu par les extraits de recherche le 15 décembre 2026) : sur iOS et macOS, la notification affiche les marques Markdown brutes (`**`, `||`, jetons de mention) ; la demande propose de traiter le texte avant l’envoi et de remplacer un message à spoiler par un texte neutre.
- Fenêtre « Voir les réactions » : sources de la fiche `mise-en-forme-super-reactions-gif.md` (J58b) ; Discord ne documente pas sa navigation au clavier. Règle suivie : le modèle « Tabs » de l’ARIA Authoring Practices Guide du W3C (un seul onglet dans l’ordre de tabulation, flèches entre onglets, Début et Fin).
- Résumés par IA, groupes inactifs, préréglages de jeux, Petit Bac, bilans d’échecs et noms d’ouvertures : fonctions absentes de Discord ; les lignes concernées décrivent la règle propre à rcord.

## 1. Notifications poussées en texte lisible

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | Discord pousse le Markdown brut (`**gras**`, `~~barré~~`, titres, citations) sur iOS et macOS | le texte poussé est lu par le même analyseur que l’écran (`mention_scan::readable`) : gras, italique, souligné, barré, titres, sous-texte, citations, code en ligne et blocs de code perdent leurs marques ; les échappements gardent le caractère échappé | adapté à rcord : Discord laisse passer les marques, rcord les retire |
| 1.2 | Lien masqué `[texte](adresse)` | devient son texte ; `<https://…>` devient l’adresse | adapté à rcord : même raison |
| 1.3 | Mentions affichées en jetons (`<@id>`) dans la notification | `@Nom` pour un membre du serveur (ou de la conversation privée), `@Rôle` pour un rôle du serveur, `#salon` pour un salon que le destinataire voit, `#salon inaccessible` sinon ; un jeton inconnu reste tel quel ; l’horodatage `<t:…>` devient une date UTC lisible et `<:nom:id>` devient `:nom:` | adapté à rcord : Discord affiche les jetons bruts |
| 1.4 | Spoiler dévoilé dans la notification (iOS, Android) | chaque `||…||` devient `[spoiler]`, de longueur fixe, imbriqué ou non ; un message d’un salon Spoiler reste remplacé en entier par « Spoiler » (J58a) | adapté à rcord : Discord dévoile le spoiler, rcord jamais |
| 1.5 | Mode streamer : Discord coupe les notifications du bureau | la règle de J58-fix-a reste en place : selon le réglage, la notification d’un compte en mode streamer est voilée (titre et texte neutres) ou n’est pas envoyée | adapté à rcord (J58-fix-a), inchangé |
| 1.6 | Coupe du texte | 180 caractères au plus, coupés entre deux graphèmes (accents combinés, emojis ZWJ, drapeaux jamais coupés), suivis de `…` | adapté à rcord : Discord ne documente pas sa coupe |
| 1.7 | Conversation secrète | toujours « Message chiffré de bout en bout », aucun nom résolu | adapté à rcord : absent de Discord |

## 2. Résumés, avis de départ, nettoyage des groupes et alertes

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | — (pas de résumés automatiques sur Discord) | un message couvert modifié (par son auteur ou par une application), supprimé (par son auteur ou un modérateur), purgé par lot (par un membre ou un robot), par bannissement, par suppression de compte, expiré (message éphémère) ou effacé par la conservation des messages (ces deux derniers cas depuis le premier audit) rend le résumé périmé et émet `CHANNEL_SUMMARIES_UPDATE` ; le tiroir « Sujets récents » ouvert et le bandeau « Ce que vous avez manqué » le retirent sans rechargement. Désactiver les résumés du serveur émet aussi `CHANNEL_SUMMARIES_UPDATE` pour chaque salon dont les résumés sont effacés, et couper ou rendre l’IA de l’instance pour chaque salon qui a des résumés (second audit : seul `GUILD_UPDATE` partait dans le premier cas, rien dans le second ; le tiroir ouvert gardait ses sujets). La suppression du salon ou du serveur emporte ses résumés ; `CHANNEL_DELETE` ou `GUILD_DELETE` ferme le tiroir et le bandeau. Un test e2e par chemin. Limite : `rcord-cli admin purge`, lancé hors du serveur, n’annonce rien (section 9 d’`ETAT_PROJET.md`) | adapté à rcord : fonction propre à rcord |
| 2.2 | — | un résumé retiré par un modérateur disparaît de même (déjà vrai avant J58-fix-c, désormais couvert par un test) | adapté à rcord |
| 2.3 | — | l’avis de départ d’un groupe renommé « Utilisateur supprimé » après une suppression de compte part en `DM_MESSAGE_UPDATE` vers les membres du groupe | adapté à rcord |
| 2.4 | — | « Il vous en restera N » compte tous vos groupes côté serveur (`group_count`), y compris ceux qui ne sont plus dans votre liste de conversations | adapté à rcord : un groupe ne se ferme pas dans rcord (seule une conversation à deux se ferme) ; le compte vient du serveur pour couvrir les groupes au-delà des 200 conversations listées |
| 2.5 | — | une alerte « ami en ligne » qui échoue pour un destinataire n’empêche pas les suivantes ; l’échec est journalisé une fois | adapté à rcord |
| 2.6 | — | bandeau « Ce que vous avez manqué » vérifié à 1 440×900, 1 280×720 et 390×844 ; au chargement d’une page ouverte directement sur un salon, le séparateur des non-lus, que le bandeau suit, a manqué par intermittence (défaut antérieur, hors du code touché par ce correctif) | non fait : séparateur au chargement de la page à corriger, inscrit en sections 9 et 11 d’`ETAT_PROJET.md` |

## 3. Onglets de la fenêtre des réactions

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Fenêtre des réactions par emoji | inchangée (J58b) | identique |
| 3.2 | Navigation au clavier des onglets | modèle ARIA : un seul onglet dans l’ordre de tabulation, flèches (gauche, droite, haut, bas) avec bouclage, Début et Fin ; l’onglet atteint est sélectionné et annoncé (`aria-selected`, nom « emoji, N réactions ») ; le panneau est un `tabpanel` nommé par l’onglet actif ; quand la sorte choisie (Réactions ou Super Réactions) est vide, son message est le `tabpanel` nommé par l’onglet de la sorte (premier audit : sans lui, `aria-controls` des sortes visait un élément absent, violation axe critique) | adapté à rcord : Discord ne documente pas son clavier, rcord suit l’APG |

## 4. Préréglages et Petit Bac

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | — | à cinq préréglages, « Enregistrer ces réglages » reste actif ; un nom existant (proposé par la saisie) remplace le préréglage ; un nom nouveau est refusé avec le message « 5 préréglages au plus par jeu : supprimez-en un d’abord. » | adapté à rcord : fonction propre à rcord |
| 4.2 | — | les catégories du Petit Bac se réordonnent au doigt par leur poignée (44 px sur écran tactile), à côté des flèches et du glisser-déposer à la souris | adapté à rcord |

## 5. et 6. Bilans d’échecs et écran de revue

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | — | « Rapide » demandé après un « Approfondi » en échec ressert le bilan déjà calculé, sans relancer le moteur | adapté à rcord |
| 5.2 | — | une partie au-delà des plafonds (PGN 64 Kio, rapport 1 Mio) est enregistrée tronquée : PGN sans horloges puis sans les derniers coups (résultat `*`), rapport limité aux premiers demi-coups ; l’écran l’annonce par « Partie très longue : le bilan affiche les N premiers demi-coups sur M, le reste n’a pas pu être gardé. » | adapté à rcord |
| 5.3 | — | un bilan dont les noms ont été lus avant la suppression d’un compte n’est jamais enregistré : l’insertion vérifie les noms dans la même requête, et la demande relit les noms jusqu’à trois fois avant de répondre 503 | adapté à rcord |
| 6.1 | — | les marqueurs de la courbe sont des boutons nommés « Aller au coup … », un seul dans l’ordre de tabulation, flèches, Début et Fin entre eux, Entrée ou clic pour aller au coup | adapté à rcord |
| 6.2 | — | bouton « Lancer l’analyse approfondie » une fois le bilan rapide prêt, progression dans le panneau latéral, bilan rapide gardé à l’écran, refus en français (file pleine, 4 bilans par personne, Stockfish absent avec le nouveau code `40147`, partie trop longue ou sans coups), état d’échec avec relance | adapté à rcord |

## 7. Noms d’ouvertures

| # | Référence | rcord | Marque |
| --- | --- | --- | --- |
| 7.1 | — | graphie unique « est-indienne », « ouest-indienne », « bogo-indienne » ; « Partie » pour les débuts 1.e4 e5 nommés par le deuxième coup des Blancs (C23 « Partie du fou ») ; noms douteux et codes doublés signalés sans suppression ; les bilans déjà enregistrés gardent l’ancien nom | adapté à rcord : fonction propre à rcord |
