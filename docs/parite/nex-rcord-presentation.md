# Fiche de parité : présentation de Nex, centre d’aide et panneau de configuration (J51a-ui)

Fiche du jalon J51a-ui (3 décembre 2026). Elle couvre la présentation des réponses, panneaux et fenêtres de Nex (`bots/nex-rcord/`, paquet `nex_rcord/ui/`). Discord n’a ni centre d’aide ni panneau de configuration pour les robots : la référence est ce que Discord offre aux applications (réponses éphémères, mise à jour en place, composants, fenêtres) et la pratique des robots du marché (MEE6, Dyno, Carl-bot, DraftBot). Les captures de l’ancien Nex n’ont servi qu’à fixer le niveau de richesse attendu.

Chaque ligne est marquée :

- **identique** ;
- **adapté à rcord**, avec la raison ;
- **non fait**, avec la raison ; la ligne est reprise en section 11 d’`ETAT_PROJET.md`.

« Non documenté, comportement constaté » signale un usage des robots du marché que leur documentation ne décrit pas.

## Sources consultées (3 décembre 2026)

- Receiving and Responding (réponse éphémère, `UPDATE_MESSAGE` pour un composant, `MODAL`, jeton de 15 min) : https://docs.discord.com/developers/interactions/receiving-and-responding
- Component Reference (boutons, menus de texte, de rôles et de salons, `default_values`, `channel_types`, champs de fenêtre) : https://docs.discord.com/developers/components/reference
- Message Resource (embeds et leurs limites) : https://docs.discord.com/developers/resources/message
- Application Commands (sous-commandes, options, `default_member_permissions` qui cache une commande à qui n’a pas la permission) : https://docs.discord.com/developers/interactions/application-commands
- Ephemeral Messages FAQ : https://support-apps.discord.com/hc/en-us/articles/26501839512855-Ephemeral-Messages-FAQ
- Using Apps on Discord (liste des commandes d’une application dans le sélecteur `/`) : https://support.discord.com/hc/en-us/articles/21334461140375-Using-Apps-on-Discord
- Using Webhooks and Embeds : https://discord.com/safety/using-webhooks-and-embeds
- MEE6, extension Moderator (`/warn`, `/infractions`) : https://wiki.mee6.xyz/plugins/moderator
- Fiches du dépôt : `docs/parite/nex-rcord-socle-moderation.md` (J51a-1) et `docs/parite/affichage-embeds-composants.md` (J51a-ui).

## 1. Réponses

- [x] Panneaux personnels éphémères (« Visible uniquement par vous »), panneaux publics avec un bouton « Fermer » qui supprime le message. — **identique** aux robots ; aucune commande de Nex n’ouvre encore de panneau public, le bouton est prêt dans le kit et testé.
- [x] Clics et fenêtres qui mettent à jour le panneau en place, sans nouveau message. — **identique** (`UPDATE_MESSAGE`).
- [x] Panneau expiré : message éphémère « Ce panneau a expiré. », avec le remède « Relancez la commande : un panneau reste actif 15 minutes. » — **identique** aux robots (pagination qui expire), non documenté, comportement constaté ; 15 min comme le jeton d’interaction de Discord.
- [x] Clic d’un autre membre : « Ce panneau a été ouvert par @… : seule cette personne peut s’en servir. », avec le remède « Lancez vous-même la commande ». — **identique** aux robots, non documenté, comportement constaté.
- [x] Bouton d’une version précédente de Nex : « Ce bouton n’est plus valable : relancez la commande. » — **identique** aux robots.
- [x] Succès, erreur et refus : titre court, cause, « Que faire », permission manquante nommée (« Vous n’avez pas la permission de faire cela. » ou « Il me manque une permission pour faire cela. »). — **identique** aux robots ; la permission est nommée avec les libellés de l’interface rcord.
- [x] Délai entre deux utilisations affiché dans la fiche de la commande. — **identique** aux robots.

## 2. Présentation

- [x] Une couleur par catégorie (Général, Modération, Configuration, Menus contextuels) et quatre tons (succès, avertissement, erreur, information). — **adapté à rcord** : couleurs choisies pour garder un contraste d’au moins 3 contre la surface des messages dans les six thèmes de rcord, vérifié par test.
- [x] Emoji seulement où ils aident : icône de catégorie, rubrique, verrou d’une commande interdite, emoji d’option de menu. — **adapté à rcord** (consigne du jalon : pas d’emoji décoratif à chaque ligne).
- [x] L’information importante d’abord : titre qui répond à la question, détails en champs, aide en pied de page. — **identique** aux robots.
- [x] Seule la syntaxe slash est montrée (`/mod warn membre1:@membre [raison:texte]`). — **adapté à rcord** : les commandes à préfixe sont retirées (voir `docs/parite/nex-rcord-socle-moderation.md`, section 2).
- [x] Fenêtres avec exemples dans le champ (« Ex. … ») et limites dans le libellé ou le compteur. — **identique** aux robots ; la limite est appliquée par le champ (`min_length`, `max_length`).

## 3. Centre d’aide (`/help`)

- [x] Accueil : nombre de commandes et commande principale par catégorie, nombre de commandes non autorisées pour vous, menu des catégories, bouton « Rechercher ». — **identique** aux `/help` des robots (Dyno, Carl-bot), non documenté, comportement constaté.
- [x] Liste d’une catégorie, 10 commandes par page : « Précédent », « Page x sur y », « Suivant », « Retour » ; menu pour ouvrir une fiche. — **identique** aux robots.
- [x] Fiche d’une commande : syntaxe slash, exemple, options avec leur description et « obligatoire » ou « facultative », permission requise, délai, votre accès. — **identique** aux robots ; plus détaillée que le sélecteur `/` de Discord, qui ne montre que la description et les options.
- [x] Commandes que vous ne pouvez pas utiliser marquées 🔒 et « Non autorisée pour vous ». — **adapté à rcord** : Discord cache ces commandes du sélecteur ; Nex les montre marquées pour qu’un membre sache à qui demander.
- [x] Menus contextuels dans l’aide, avec l’endroit où les trouver (« Clic droit sur un membre › Applications › … », ou sur un message). — **identique** au chemin de Discord.
- [x] Recherche par fenêtre, insensible aux accents et à la casse, sur le nom, la description et les options, en français et en anglais ; un seul résultat ouvre directement la fiche. — **adapté à rcord** : le sélecteur de Discord filtre par nom ; la recherche de Nex couvre aussi les descriptions.
- [x] Liste tirée du registre des commandes : une commande ajoutée apparaît sans retoucher l’aide. — **identique** aux robots.

## 4. Panneau de configuration (`/config voir`)

- [x] Accueil : état de chaque rubrique (journaux, langue, sanctions, rôles modérateurs, traduction), nombre de cas, menu des rubriques. — **adapté à rcord** : les robots du marché passent par un tableau de bord web ; Nex reste dans le salon, sans site à héberger (auto-hébergement).
- [x] Salon des journaux choisi dans un menu de salons limité aux salons textuels, valeur actuelle présélectionnée, bouton « Désactiver les journaux ». — **identique** aux contrôles de Discord.
- [x] Rôles modérateurs choisis dans un menu de rôles (0 à 10), rôles actuels présélectionnés. — **identique**.
- [x] Langue et traduction par menu ; paliers, expiration et modèle du MP par fenêtre préremplie ; MP de sanction par bouton. — **identique** aux robots.
- [x] Chaque changement s’applique tout de suite et le panneau affiche « Réglage enregistré » au-dessus de la rubrique à jour. — **identique**.
- [x] Effacement des données du serveur en deux étapes, annulable. — **identique** aux robots.
- [x] Diagnostic (permissions de Nex et réglages) avec bouton « Actualiser ». — **identique** (initiative de J51a-1, mise en forme J51a-ui).
- [x] `/config` ouvre le panneau par `/config voir`. — **adapté à rcord** : `/config` porte déjà des sous-commandes, et Discord interdit qu’une commande à sous-commandes soit lancée seule.

## 5. Modération

- [x] Fiche d’un cas : numéro et action en titre, raison, membre, modérateur, durée, état d’un avertissement, MP, cas lié, date ; boutons « Modifier la raison », « Voir le casier », « Supprimer ». — **identique** aux robots.
- [x] Casier paginé, 5 cas par page, menu pour ouvrir un cas, retour au casier depuis la fiche. — **identique** aux robots (MEE6 `/infractions`).
- [x] Suppression d’un cas confirmée en deux temps, dans le même panneau. — **identique** aux robots.
- [x] Réponse à une sanction : carte du cas avec raison, durée, MP envoyé ou non, bouton « Voir le cas ». — **identique** aux robots.
- [x] Plusieurs membres avertis d’un coup : carte de synthèse « Avertissements : x sur y » et raison de chaque échec. — **identique** aux robots.
- [x] Message du journal : la fiche du cas, à la couleur du ton de l’action ; pour une action sur un salon (verrou, mode lent, purge), carte titrée par l’action avec le salon, le modérateur et le détail. — **identique** aux robots.
- [x] MP de sanction : serveur, sanction, raison, durée ; le modérateur seulement si un modèle le demande (`{moderateur}`). — **adapté à rcord** : par défaut, Nex ne nomme pas le modérateur (protection des modérateurs) ; le MP reste en texte, car le serveur n’accepte qu’un MP de robot en texte seul.
- [x] Signalement au staff : carte dans le salon du journal, raison en description. — **identique** aux robots.

## 6. Accessibilité

- [x] Verrou doublé d’un texte (« non autorisée(s) pour vous »), jamais la couleur seule. — **adapté à rcord** (règle de `SKILL.md`).
- [x] Parcours au clavier et au lecteur d’écran par les composants de rcord (boutons, menus, fenêtres). — **identique** au reste de l’interface ; axe-core sans violation grave dans le scénario Chrome de J51a-ui.
