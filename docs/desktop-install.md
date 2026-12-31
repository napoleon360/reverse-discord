# Application de bureau : installation et système

## Où en est chaque système

| Système | État |
|---|---|
| Windows 10 et 11 (64 bits) | Application livrée, avec un installateur |
| macOS | Le code compile dans la CI, non essayé. Aucun paquet, aucune fonction de bureau |
| Linux | Le code compile dans la CI, non essayé. Aucun paquet, aucune fonction de bureau |

Sous macOS et Linux, ouvrez l’adresse de votre serveur dans un navigateur : le client web y a les messages, la voix, la vidéo et le partage d’écran.

## Windows

### Installer

Lancez `rcord_1.0.0_x64-setup.exe`, sans droit d’administrateur. Les étapes, l’avertissement SmartScreen et l’installation sans question sont décrits dans le [guide utilisateur, section 18](guide-utilisateur.md#18-application-de-bureau-windows-et-accès-par-un-lien). WebView2, le moteur web de Microsoft, est déjà présent sur un Windows à jour.

### Ce qui est gardé sur l’ordinateur

| Quoi | Où |
|---|---|
| Programme | `%LOCALAPPDATA%\rcord` |
| Réglages, brouillons, clés de chiffrement, jeton d’accès (1 heure par défaut) | `%LOCALAPPDATA%\app.rcord.desktop` |
| Préférences de la fenêtre et de l’overlay | `%APPDATA%\app.rcord.desktop` |
| Jeton de session de chaque compte (14 jours par défaut, prolongé à chaque usage) | Gestionnaire d’identification de Windows |

### Le coffre de Windows

Chaque compte a sa propre entrée dans le Gestionnaire d’identification, nommée `rcord session <serveur> compte <identifiant>`. Le nom ne contient ni votre jeton, ni votre adresse e-mail. L’entrée reste sur cet ordinateur : elle ne suit pas un profil itinérant.

**Ce que cela protège.** Une copie des fichiers de rcord ne suffit plus à prolonger vos sessions.

**Ce que cela ne protège pas.** Un programme lancé sous votre compte Windows peut lire le coffre. Le jeton d’accès reste dans les données de rcord : une copie de ces fichiers ouvre donc la session jusqu’à ce qu’il expire. Après le passage au coffre, l’ancien fichier peut garder des traces du jeton sur le disque. À chaque renouvellement, rcord note d’abord le nouveau jeton dans ses données, au cas où il se fermerait avant la réponse du coffre, puis l’en efface dès que le coffre l’a confirmé. Cette copie peut laisser les mêmes traces.

**Au premier démarrage après la mise à jour**, rcord écrit chaque session dans le coffre, la relit, la compare, puis efface l’ancienne copie. Vous restez connecté. Si le coffre refuse, est plein ou manque, l’ancienne copie reste en place et rcord marche comme avant : Paramètres, « Bureau », « Sessions de cet ordinateur » dit où sont vos sessions.

**Si le coffre ne répond pas**, au démarrage ou plus tard, rcord n’efface rien et ne vous déconnecte pas. Une session déjà ouverte continue. Une session à rouvrir attend le coffre : l’écran de connexion le dit, et rcord réessaie tout seul, puis à chaque retour sur sa fenêtre. Si cela dure, redémarrez l’ordinateur ou connectez-vous avec votre mot de passe. Après 30 secondes, une session qui n’est pas encore passée au coffre s’ouvre depuis les données de rcord. Pendant ce temps, une session renouvelée est gardée dans les données de rcord ; elle retourne au coffre dès qu’il répond.

**Une entrée du coffre s’efface** quand vous vous déconnectez, retirez ou supprimez un compte, quand le serveur répond que la session est fermée, ou au lancement si plus aucun compte de rcord ne la réclame. Une panne, un portail d’hôtel ou un serveur injoignable n’effacent rien.

**Revenir à une version plus ancienne de rcord** demande de vous reconnecter : elle ne connaît pas le coffre.

### Désinstaller

« Paramètres », « Applications installées », rcord, « Désinstaller ». La case « Supprimer les données de l’application » efface les deux dossiers `app.rcord.desktop`.

Les entrées du coffre restent. Pour ne rien laisser, déconnectez chaque compte dans rcord avant de désinstaller. Après coup, ouvrez le « Gestionnaire d’identification », « Informations d’identification Windows », et supprimez les entrées dont le nom commence par `rcord session`. Une entrée oubliée ne sert plus à rien une fois la session expirée ou fermée depuis un autre appareil (Paramètres, « Appareils »).

## Compiler

La fonction Cargo `desktop-gui` construit l’application. Elle se compile sur les trois systèmes ; les fonctions propres à Windows ont ailleurs une réponse « non disponible ».

```bash
cd apps/desktop/ui && npm ci && npx vite build && cd ../../..
cargo check -p rcord-desktop --features desktop-gui
```

Bibliothèques nécessaires sous Debian et Ubuntu, d’après la [page officielle de Tauri](https://v2.tauri.app/start/prerequisites/) :

```bash
sudo apt install libwebkit2gtk-4.1-dev build-essential curl wget file \
  libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
```

La fonction `desktop-trial` construit une version d’essai séparée : autre nom, autre dossier de données, autre préfixe dans le coffre, sans démarrage avec Windows. Une version livrée ne se construit jamais avec elle.
