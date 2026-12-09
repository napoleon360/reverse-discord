# Parité Discord — Compte v2 : e-mail, mot de passe oublié, changement de pseudo, passkeys, connexion par QR Code, notes privées (J55)

Fiche de référence construite avant le code. Chaque ligne porte sa marque : **identique**, **adapté à rcord** (avec la raison) ou **non fait** (avec la raison, reporté en section 11 d’`ETAT_PROJET.md`). Quand la documentation de Discord contredit la consigne du jalon, la consigne l’emporte et la ligne est marquée « adapté à rcord ».

## Sources consultées

Vues par les extraits de recherche (`support.discord.com` refuse la lecture directe) :

- `https://support.discord.com/hc/en-us/articles/12620128861463-New-Usernames-Display-Names` et `https://support.discord.com/hc/en-us/articles/213480948-How-do-I-change-my-Username` (deux changements de pseudo par semaine, 2 à 32 caractères, compte vérifié par e-mail ou téléphone pour réclamer un pseudo).
- `https://support.discord.com/hc/en-us/articles/25966860846231-Security-Keys-Passkeys-and-Passwordless-Login-on-Discord` (16 clés au plus, section « Clés de sécurité » des réglages, « Or, sign in with Passkey », clé physique en second facteur).
- `https://discord.com/blog/how-discord-modernized-mfa-with-webauthn` (WebAuthn côté serveur, passkeys découvrables).
- `https://support.discord.com/hc/en-us/articles/360039213771-QR-Code-Login-FAQ` (Réglages → « Scanner un QR Code », code valable 2 minutes, « Se connecter » ou « Annuler », avertissement d’hameçonnage).
- `https://support.discord.com/hc/en-us/articles/218410947-How-to-Reset-or-Change-Your-Forgotten-Password-on-Discord`, `https://support.discord.com/hc/en-us/articles/32557375603479-Discord-Login-Email-Troubleshooting-Guide`, `https://support.discord.com/hc/en-us/articles/213219267-Resending-Verification-Email` (« Mot de passe oublié ? » sur l’écran de connexion, réponse identique que l’adresse existe ou non, bannière « Renvoyer » dans Mon compte, support qui ne révèle jamais l’adresse d’un compte).
- `https://support.discord.com/hc/en-us/articles/360057027354-How-to-Log-In-to-your-Discord-Account`, `https://support.discord.com/hc/en-us/articles/219576828-Setting-up-Multi-Factor-Authentication`.

Sources secondaires, jamais seules pour une ligne marquée « identique » : fils de la communauté `support.discord.com/hc/en-us/community/posts/…` sur les notes (`360039776532`, `24457196596759`, `23508432312215`, `20054140185623`) et sur la connexion par QR Code (`360056255592`, `360056082111`).

## 1. E-mail du compte

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 1.1 | E-mail obligatoire à l’inscription | e-mail facultatif ; l’instance fonctionne entièrement sans e-mail ni SMTP | adapté à rcord : auto-hébergement, une instance familiale n’a pas de relais SMTP |
| 1.2 | Réglages → Mon compte → E-mail : ajouter ou modifier, avec le mot de passe | même entrée, sous confirmation récente (mot de passe, code 2FA ou passkey) | identique |
| 1.3 | Lien de vérification envoyé à la nouvelle adresse ; bannière « Renvoyer » | lien de 30 min à usage unique ; bouton « Renvoyer le lien » limité en débit ; statut « vérifiée » ou « en attente » | identique |
| 1.4 | L’ancienne adresse reste active jusqu’à la vérification de la nouvelle ; l’ancienne est prévenue | `pending_email` : l’adresse vérifiée reste active jusqu’à la confirmation ; e-mail d’avertissement à l’ancienne | identique |
| 1.5 | Retirer l’e-mail | impossible sur Discord ; rcord permet « Retirer l’adresse » sous confirmation récente | adapté à rcord : l’e-mail est facultatif |
| 1.6 | L’adresse n’est jamais montrée aux autres membres | jamais dans `User`, `USER_UPDATE` ni le Gateway ; seulement `GET /users/@me/account` et l’export RGPD | identique |
| 1.7 | Adresse déjà utilisée : message explicite | message générique (« si cette adresse peut être utilisée, un lien lui a été envoyé ») | adapté à rcord : aucune fuite d’existence d’un compte |
| 1.8 | Lien ouvert dans un navigateur | page `/verify-email` servie par l’instance ; rien n’est consommé par un `GET` (scanners de liens), action sur clic | identique |

## 2. Mot de passe oublié

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 2.1 | « Mot de passe oublié ? » sur l’écran de connexion | même lien, visible seulement si l’instance a un SMTP (`email_enabled`) | adapté à rcord : sans SMTP, l’administrateur réinitialise le mot de passe depuis le Panneau Admin |
| 2.2 | Saisie de l’adresse, réponse identique qu’elle existe ou non | réponse HTTP 202 identique, envoi en tâche de fond, débit limité par IP et par empreinte d’adresse | identique |
| 2.3 | Lien de réinitialisation par e-mail | jeton de 256 bits, 20 min, usage unique, page `/reset-password` | identique |
| 2.4 | Nouveau mot de passe soumis aux règles habituelles | même politique que l’inscription (longueur, mots courants, pseudo) | identique |
| 2.5 | Code 2FA demandé avant la réinitialisation quand la 2FA est active | la 2FA et les passkeys restent actives ; le code est demandé à la connexion suivante | adapté à rcord : même protection, le second facteur protège la session ouverte, pas le formulaire |
| 2.6 | Toutes les sessions sont fermées | révocation atomique de toutes les sessions, coupure gateway, voix et relais, appareils de confiance oubliés, alerte dans le compte système | identique |
| 2.7 | Avertissement sur les données chiffrées | avertissement : appareils déconnectés, clé de récupération E2EE nécessaire pour relire l’historique | adapté à rcord : Discord n’a pas d’E2EE de messages |

## 3. Changement de pseudo

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 3.1 | Réglages → Mon compte → Nom d’utilisateur → Modifier, avec le mot de passe | même entrée, confirmation récente | identique |
| 3.2 | Deux changements par semaine | un changement tous les 7 jours par défaut (`RCORD_USERNAME_COOLDOWN_DAYS`), date du prochain changement affichée | adapté à rcord : réglable par l’administrateur, consigne du jalon |
| 3.3 | 2 à 32 caractères, unicité | mêmes bornes, unicité canonique anti-homographes (SEC-007), noms réservés refusés | identique |
| 3.4 | Compte vérifié par e-mail ou téléphone pour réclamer un pseudo | aucune vérification exigée | adapté à rcord : e-mail facultatif |
| 3.5 | L’identifiant numérique ne change pas ; les autres voient le nouveau nom | `user_id` inchangé ; `USER_UPDATE` diffusé aux serveurs, amis et MP | identique |

## 4. Passkeys (WebAuthn / FIDO2)

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 4.1 | Réglages → Mon compte → Clés de sécurité : ajouter une clé nommée | Mon compte → Passkeys : « Ajouter une passkey » avec un nom (« Windows Hello », « YubiKey »…) sous confirmation récente | identique |
| 4.2 | 16 clés au plus | 10 au plus | adapté à rcord : consigne du jalon |
| 4.3 | Supprimer une clé | suppression en deux temps sous confirmation récente, alerte de sécurité | identique |
| 4.4 | « Se connecter avec une passkey » sans pseudo | passkey découvrable (`residentKey: "required"`, `userVerification: "required"`) | identique |
| 4.5 | Clé de sécurité physique en second facteur après le mot de passe | une passkey vérifiée (UV) connecte seule ; pas de passkey comme second facteur du mot de passe | adapté à rcord : la passkey vérifiée vaut déjà deux facteurs ; consigne du jalon |
| 4.6 | Confirmation d’une action sensible par la clé | « Confirmer avec une passkey » dans la fenêtre de confirmation récente (`/auth/sudo/passkey`) | identique |
| 4.7 | Application de bureau | `rcord.exe` passe par `webauthn.dll` (Windows Hello, clés USB, téléphone) avec l’hôte public de l’instance | identique (compilé et testé unitairement, non essayé avec un vrai Windows Hello) |
| 4.8 | Clonage d’une clé | compteur de signature : rejet et alerte si `stored > 0` et `new ≤ stored` | identique |
| 4.9 | Navigateur sans WebAuthn | bouton masqué, réglage expliqué | identique |

## 5. Connexion par QR Code

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 5.1 | QR Code sur l’écran de connexion du navigateur et de l’application de bureau | bouton « Se connecter avec un QR Code » ; QR Code SVG dessiné par le client | adapté à rcord : affiché à la demande et non en permanence, pour tenir le budget de démarrage |
| 5.2 | Valable 2 minutes, à rafraîchir | 2 min, compte à rebours, « Nouveau code » | identique |
| 5.3 | Scanner depuis l’application mobile connectée (Réglages → Scanner un QR Code) | Paramètres → Appareils → « Connecter un appareil par QR Code » : « Scanner avec la caméra » quand le navigateur sait lire un QR Code (`BarcodeDetector`), sinon coller le contenu du code | adapté à rcord : pas d’application mobile native, le client web et `rcord.exe` font office de scanner |
| 5.3 b | Le QR Code ouvert par l’appareil photo du téléphone lance l’application | lien `rcord://qr-login/…` non pris en charge par `rcord.exe` (seul `rcord://invite/…` l’est) | non fait : demande d’étendre `deeplink.rs` et l’enregistrement du schéma ; reporté en section 11 |
| 5.4 | Écran de confirmation « Se connecter » / « Annuler » | même écran avec l’adresse, l’appareil et le navigateur du demandeur | identique |
| 5.5 | Avertissement contre l’hameçonnage | « Ne validez jamais un QR Code envoyé par quelqu’un d’autre » | identique |
| 5.6 | État « scanné, confirmez sur votre téléphone » côté demandeur | état `scanned` affiché | identique |
| 5.7 | Poignée de main chiffrée (clé RSA du demandeur) | secret de relève `poll_secret` gardé en mémoire par le demandeur, jamais dans le QR Code ; seules des empreintes sont en base | adapté à rcord : même garantie (le code scanné seul ne donne pas la session) |
| 5.8 | Connexion approuvée journalisée | session dans Appareils et sessions, alerte de sécurité dans le compte système | identique |

## 6. Notes privées sur un utilisateur

| # | Discord | rcord | Marque |
| --- | --- | --- | --- |
| 6.1 | Note visible de soi seul | isolation stricte par `owner_id` (J20) | adapté à rcord : comportement de Discord connu seulement par les fils de la communauté, sans page officielle ; rcord le reprend (J20 ; isolation vérifiée par l’e2e J55) |
| 6.2 | Note dans le popout du profil | champ « Note » du popout | adapté à rcord : comportement de Discord connu seulement par les fils de la communauté, sans page officielle ; rcord le reprend (popout de J55-HS-b, champ ajouté en J55) |
| 6.3 | Note dans le profil complet | champ « Note » du profil complet | adapté à rcord : comportement de Discord connu seulement par les fils de la communauté, sans page officielle ; rcord le reprend (profil complet de J20) |
| 6.4 | Enregistrement à la sortie du champ | enregistrement au `blur`, à Entrée (Maj+Entrée pour un saut de ligne) et en différé pendant la frappe | adapté à rcord : comportement de Discord connu seulement par les fils de la communauté, sans page officielle ; rcord le reprend (Entrée et Maj+Entrée ajoutés en J55) |
| 6.5 | « Ajouter une note » au clic droit | entrée « Ajouter une note » du menu contextuel existant (ouvre le profil complet sur la note) | adapté à rcord : comportement de Discord connu seulement par les fils de la communauté, sans page officielle ; rcord le reprend (menu contextuel de J20) |
| 6.6 | Export des données | notes dans l’export RGPD (J20) | adapté à rcord : export RGPD propre à rcord, Discord n’en documente pas le contenu pour les notes |

## 7. Bilan après réalisation

- Toutes les lignes marquées « identique » ou « adapté à rcord » sont livrées et vérifiées par l’e2e `e2e_j55_account_v2_passkeys_qr` et le scénario Chrome de J55 (authentificateur virtuel WebAuthn de Chrome, deux contextes pour le QR Code, six thèmes, trois tailles d’écran).
- Non fait : 5.3 b (lien `rcord://qr-login/…`), reporté en section 11 d’`ETAT_PROJET.md`.
- Non essayé en conditions réelles : 4.7 (`webauthn.dll` dans `rcord.exe`), l’envoi réel d’un e-mail par un relais SMTP (1.3, 1.4, 2.3), la caméra de 5.3.
