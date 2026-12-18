# Nouveautés

Chaque titre est un numéro de version. GitHub publie une version dès que son numéro change dans `Cargo.toml`.

## 0.7.0

- Désinstallation plus complète : GoAway trouve aussi les services, les tâches planifiées, les règles du pare-feu, le démarrage automatique et les réglages communs à tout le PC.
- Windows demande l'autorisation une seule fois, et seulement s'il y a quelque chose de ce genre à enlever. Si vous refusez, le reste est quand même nettoyé.
- Chaque réglage est copié avant d'être supprimé.

## 0.6.0

- Nettoyage de Windows : anciens pilotes, copies de mémoire des plantages, vieilles mises à jour, réserve de mises à jour, composants remplacés et anciens points de restauration.
- Windows demande l'autorisation avant la recherche. Rien ne part sans confirmation, et GoAway rend ses droits administrateur à la fin.
- Un pilote utilisé n'est jamais supprimé, et le point de restauration le plus récent est toujours gardé.

## 0.5.1

- Le dossier commun des modules audio n'est plus attribué à l'une des applications rangées dedans : chaque gros module a son bloc.
- La carte choisit mieux la place de chaque catégorie, et ne laisse plus de trait à la place d'un tout petit bloc.
- Le nettoyage signale aussi les séries de dossiers temporaires semblables, et le nom du fichier qui peut désigner leur programme.

## 0.5.0

- La carte réunit les blocs d'une même marque ou d'une même application, avec leurs données.
- Un clic sur un bloc montre ce qu'il contient, et on peut entrer dans ses dossiers.
- Windows n'est plus un seul gros bloc : système, pilotes, mises à jour, plantages, points de restauration et dossiers illisibles sont séparés.
- Les restes d'applications désinstallées ont leur bloc, dans « À examiner ».
- La taille d'une application compte aussi ses données.
- Le nettoyage signale les programmes qui laissent sans cesse le même gros fichier temporaire.
- La courbe de l'espace libre est conservée d'une version à l'autre.

## 0.4.2

- Désinstaller un module audio ne propose plus de jeter le dossier commun des modules (VST3, VST2, CLAP, AAX…).
- Un dossier n'est présenté comme un reste que si aucun programme ne s'en sert : GoAway regarde maintenant les autres disques, le menu Démarrer, les programmes ouverts, et si le dossier a changé depuis un mois.
- Le dossier d'installation n'est plus coché d'office quand son nom ne ressemble pas à celui de l'application.

## 0.4.1

- Le numéro de version est affiché à côté du nom.

## 0.4.0

- GoAway prévient quand une nouvelle version existe et l'installe en un clic.
- Les applications du Microsoft Store sont listées avec leur taille, et peuvent être désinstallées.
- La corbeille peut être vidée depuis GoAway.

## 0.3.0

- Désinstaller une application depuis la carte ou la liste, puis chercher ce qu'elle a laissé.
- Choisir les catégories affichées sur la carte.

## 0.2.0

- Supprimer les fichiers temporaires et les caches.

## 0.1.1

- Les gros dossiers partagés sont détaillés sur la carte.
