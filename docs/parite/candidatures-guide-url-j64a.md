# Candidatures, adresse personnalisée et Guide du serveur (J64a) : fiche de référence Discord

Relevée le 28 décembre 2026. Les pages du centre d'aide refusent la lecture automatique : leur contenu a été relevé par la recherche web, sans lecture directe. Un point que la recherche n'a pas confirmé porte la mention « non vérifié ».

Sources :

- <https://support.discord.com/hc/en-us/articles/29729107418519-Server-Member-Applications>
- <https://support.discord.com/hc/en-us/articles/13497665141655-Server-Guide-FAQ>
- <https://support.discord.com/hc/en-us/articles/115001542132-Custom-Invite-Link>
- <https://support.discord.com/hc/en-us/articles/11074987197975-Community-Onboarding-FAQ>
- <https://support.discord.com/hc/en-us/articles/1500000466882-Rules-Screening-FAQ>
- <https://discord.com/developers/docs/resources/guild>

## Candidatures

| Discord | rcord | Marque |
|---|---|---|
| Paramètres du serveur, « Accès » : sur invitation, sur candidature, ou visible dans Découvrir | Paramètres du serveur, « Accès » (`MANAGE_GUILD`) : sur invitation ou sur candidature. Découvrir garde son propre réglage et accepte les deux | adapté à rcord : les deux choix ne s'excluent pas |
| Questions écrites par l'équipe | 5 au plus : texte court, paragraphe, choix unique ou multiple, chacune obligatoire ou non | identique |
| Le règlement reste une étape à part | Même écran qu'avant (J38), après l'approbation, puis l'accueil (J48) | identique |
| Une personne en attente ne voit pas le serveur | Aucun salon, nom de salon, membre, présence, événement ni notification du serveur | identique |
| Examen par les membres qui peuvent expulser | `KICK_MEMBERS` ou `MANAGE_GUILD` | adapté à rcord : qui règle le formulaire peut aussi lire les réponses |
| Approuver, refuser, ouvrir un entretien | « Approuver », « Refuser » avec un motif facultatif, « Contacter » par message privé | adapté à rcord : un message privé remplace le groupe d'entretien et suit les règles des demandes de messages |
| Une candidature envoyée ne se modifie pas, elle se retire | Même chose ; le retrait efface les réponses | identique |
| Une personne refusée peut postuler de nouveau | Après 24 heures ; jamais pendant un bannissement | adapté à rcord : délai contre l'insistance |
| Une invitation créée par l'équipe peut dispenser de candidature | Aucune dispense : toute entrée passe par la même règle | non fait : une seule porte, sans exception à surveiller |
| Réglage sur ordinateur, examen aussi sur téléphone | Réglage et examen partout | adapté à rcord : même interface sur tous les écrans |
| Durée de garde des réponses (non vérifié) | 30 jours après la décision, et 30 jours sans réponse. Dit au candidat avant l'envoi | adapté à rcord : vie privée |
| Qui a refusé (non vérifié) | Jamais dit au candidat ; le motif l'est | adapté à rcord |
| Robots ajoutés par un lien d'installation | Dispensés de candidature | identique |
| Un modérateur exclu temporairement ne modère plus | Il ne lit ni ne décide plus aucune candidature tant que son exclusion dure | identique |

## Adresse personnalisée

| Discord | rcord | Marque |
|---|---|---|
| Lien `discord.gg/nom` | `/invite/nom`, sur la même page qu'une invitation, et `rcord://invite/nom` | adapté à rcord : aucun autre domaine à héberger |
| Réservé aux serveurs de niveau 3 ou partenaires | Tout serveur, avec `MANAGE_GUILD` | adapté à rcord : pas de palier payant |
| Lettres, chiffres et tirets, 25 caractères au plus | 3 à 32 caractères, lettres sans accent, chiffres et tirets | adapté à rcord : même alphabet, plus de place |
| Unique, sans tenir compte des majuscules | Même chose ; un code d'invitation existant garde toujours la priorité | identique |
| Compteur d'utilisations | Affiché dans « Accès » | identique |
| L'ancienne adresse redevient libre (délai non vérifié) | Réservée 30 jours, que seul le serveur d'origine peut reprendre, même s'il a été supprimé | adapté à rcord : contre le détournement d'un lien déjà partagé |
| Perdue sans palier payant | Jamais perdue sans une action de l'équipe | adapté à rcord |

## Guide du serveur

| Discord | rcord | Marque |
|---|---|---|
| Entrée « Guide du serveur » en haut de la liste des salons | Même place ; éteint tant que l'équipe ne l'a pas réglé | identique |
| Mot de bienvenue signé par un membre de l'équipe | Même chose ; le guide reste lisible si cette personne part | identique |
| 3 à 5 tâches pour les nouveaux membres | 3 à 5 étapes : accepter le règlement, lire un salon, écrire un premier message, choisir un rôle, compléter son profil | identique |
| Tâches liées à un salon | Aussi au règlement, aux rôles et au profil | adapté à rcord : tout ce que le serveur sait vérifier seul |
| Une tâche se coche une fois faite | Cochée par le serveur, gardée pour de bon | identique |
| Pages de ressources : des salons en lecture seule | Des salons textuels montrés comme des pages, sans champ de saisie ; leurs permissions ne changent pas | adapté à rcord : un salon existant peut servir de page |
| Image de couverture et émoji par tâche | Non repris | non fait : hors du périmètre |
| Réservé aux serveurs « Communauté » | Tout serveur | adapté à rcord |
| Visible de tous les membres une fois activé | Même chose, et chacun peut le masquer une fois terminé, puis le retrouver par le menu du serveur | adapté à rcord |
| Aperçu pour l'équipe | Dans les paramètres, sans aucune progression réelle | identique |
| Un salon caché au membre | L'étape et la page disparaissent, sans trou ni identifiant | adapté à rcord : règle de lecture commune à tout rcord |
| Une étape impossible (non vérifié) | Retirée pour qui ne peut pas la faire, et signalée à l'équipe dans les paramètres | adapté à rcord : le guide peut toujours être terminé |
| Deux personnes règlent le guide ou l'accueil en même temps (non vérifié) | Le second enregistrement est refusé et propose de relire | adapté à rcord : rien n'est effacé sans le dire |

## Limites, états et liens avec le reste

- Candidatures : 200 en attente par serveur, 20 par personne, 10 envois par heure ; motif de 300 caractères ; message de contact de 1 000.
- Adresse : 10 changements par 10 minutes, 30 essais par jour ; mots réservés refusés ; 5 anciennes adresses gardées au plus par serveur.
- Guide : message de 1 000 caractères, 7 pages, titres de 60 caractères, descriptions de 200.
- États prévus : vide, chargement, erreur avec « Réessayer », hors ligne, permission retirée, serveur en pause d'arrivées, candidature déjà traitée par quelqu'un d'autre.
- Notifications : un message de rcord au candidat pour l'acceptation et le refus ; aucune notification à l'équipe, seulement le nombre en attente, dans les paramètres et en haut de la liste des salons (adapté à rcord : pas de bruit).
- Recherche, boîte de réception : sans objet, une candidature n'est pas un message.
- Mode streamer : l'adresse personnalisée est masquée comme un code d'invitation.
- Compte protégé (J63b) : « Contacter » arrive en demande de message, comme d'un inconnu, sans rien dire du compte à l'équipe.
- Messages privés : une candidature compte comme un serveur en commun pour ce réglage. « Amis seulement », un blocage ou trois messages restés sans réponse retiennent l'envoi, et l'équipe reçoit la même réponse dans tous les cas.
