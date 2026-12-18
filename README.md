# GoAway

Montre ce qui remplit un disque Windows : jeux, applications, caches, fichiers. Dit ce qui a grossi depuis la dernière fois, et ce qui pourrait partir.

Supprime les fichiers temporaires et les caches choisis, désinstalle les applications et cherche ce qu'elles laissent. Toujours après confirmation. Vos fichiers ne quittent pas le PC : GoAway contacte seulement GitHub, au démarrage, pour savoir si une version plus récente existe.

## Installer

1. Télécharger [GoAway-installateur.exe](https://github.com/bricealbiol/GoAway/releases/latest/download/GoAway-installateur.exe).
2. Le lancer. Les versions suivantes s'installent ensuite depuis GoAway, en un clic.

L'installateur n'est pas signé : Windows affiche un avertissement au premier lancement. Choisir « Informations complémentaires », puis « Exécuter quand même ».

## Comment les chiffres sont calculés

- **Chaque octet est compté une seule fois.** La somme des blocs est égale à l'espace occupé.
- **Windows est ce qui reste** une fois le reste mesuré. Beaucoup de ses fichiers ont plusieurs noms pour un seul contenu : les additionner donnerait trop.
- **Dernière utilisation** : date de Steam pour ses jeux, sinon historique de lancement de Windows. Sans trace, GoAway affiche « Inconnue », jamais « inutilisée ».
- **Caches de shaders NVIDIA** : leurs noms n'indiquent pas le jeu. Seuls ceux qui n'ont pas changé depuis 3 mois sont comptés comme récupérables.
- **OneDrive** : un fichier resté dans le cloud compte pour zéro.

## Ce que le nettoyage supprime

La suppression est **définitive**, sans passer par la corbeille. Elle concerne seulement :

| Cache | Ce qui part |
| --- | --- |
| Fichiers temporaires | ni créés ni modifiés depuis 2 jours |
| Shaders NVIDIA, AMD, Intel et Windows | ni créés ni modifiés depuis 3 mois |
| Shaders Steam | jeux désinstallés, ou pas lancés depuis 3 mois |
| Navigateurs, Discord, Slack, VS Code | images et pages en réserve, si le programme est fermé |
| Rapports de plantage | tous |

Un fichier ouvert par un programme reste en place, et un lien n'est jamais suivi. Les vieux téléchargements et Windows.old sont montrés, jamais supprimés. La corbeille n'est vidée que si on le demande, et seulement celle du disque analysé.

Tout le code qui supprime est dans `crates/clean`.

### Windows lui-même

« Chercher dans Windows » demande l'autorisation, puis lance un second GoAway sans fenêtre, seul à avoir les droits administrateur. Il ne comprend que six noms de tâches, jamais un chemin ni une commande, et s'arrête à la fin du nettoyage.

| Tâche | Ce qui part | Ce qui reste toujours |
| --- | --- | --- |
| Plantages | Copies de mémoire de plus d'un jour | Les plus récentes |
| Mises à jour | Téléchargements de plus de 14 jours | Les plus récents |
| Réserve partagée | Par la commande prévue par Windows | |
| Pilotes | Remplacés par un plus récent du même nom | Tout pilote utilisé, le stockage, les imprimantes |
| Points de restauration | Décochés au départ | Le plus récent |
| Composants | Par l'outil DISM, si Windows le conseille | Les mises à jour en place restent désinstallables |

## Comment se passe une désinstallation

1. GoAway ouvre le programme de désinstallation prévu par l'application, ou Steam, ou Epic Games. Une application du Microsoft Store est retirée par Windows, avec ses données.
2. Une fois l'application partie, il cherche ce qu'elle a laissé : dossier d'installation, données dans AppData et ProgramData, raccourcis, réglages dans le registre, services, tâches planifiées, règles du pare-feu, démarrage avec Windows.
3. Les restes dont le nom correspond exactement sont cochés. Ce qui ressemble à des sauvegardes, ou dont le nom est seulement proche, est montré sans être coché.
4. Les fichiers choisis vont à la corbeille. Le reste est d'abord copié dans `%LOCALAPPDATA%\fr.goaway.desktop\registre` : un double-clic remet un fichier `.reg` en place, et `schtasks /create /tn Nom /xml fichier.xml` une tâche. Sans copie, rien n'est supprimé.

Un service, une tâche ou une règle du pare-feu n'est proposé que si son programme était dans le dossier de l'application et n'existe plus. Ce qui est commun à tout le PC est enlevé par le second GoAway, avec l'autorisation de la personne. Il refait lui-même toute la recherche, et n'enlève que ce qu'il retrouve.

Pas encore cherchés : les pilotes installés par une application et ses ajouts au menu du clic droit.

## Ce qui manque encore

- Les dossiers protégés (points de restauration, autres comptes) sont comptés dans « Windows ».
- L'analyse rapide, qui lit directement l'index du disque et demande les droits administrateur.

## Publier une version

1. Changer `version` dans `Cargo.toml` et `package.json`.
2. Écrire ce qui change dans `NOUVEAUTES.md`, sous un titre portant ce numéro.
3. Envoyer sur `main`. Si tous les essais passent, GitHub publie la version, et les GoAway installés la proposent.

Pour être proposée, une version doit être signée : la clé privée est dans le secret `TAURI_SIGNING_PRIVATE_KEY` du dépôt. Si elle est perdue, il faut en créer une autre et réinstaller GoAway à la main.

## Organisation

| Dossier | Rôle |
| --- | --- |
| `crates/core` | Moteur d'analyse en Rust, en lecture seule |
| `crates/clean` | Nettoyage et désinstallation, seul code qui supprime des fichiers |
| `src-tauri` | Application Windows (Tauri 2) |
| `ui` | Interface (Svelte et TypeScript) |

## Développer

Il faut Node 22, Rust et les outils de compilation C++ de Microsoft.

```sh
npm install
npx tauri dev                 # l'application
npm run dev                   # l'interface seule, avec des données inventées
cargo test -p goaway-core -p goaway-clean   # les tests du moteur
npm test                      # les tests de l'interface
```
