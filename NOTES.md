## Nouveautés 0.9.0

**Navigation mieux rangée**
- Barre latérale en 4 groupes: Optimiser, Nettoyer, Surveiller, Système.
- Onglets en haut des pages longues (Optimisations par catégorie avec le nombre de réglages actifs, Jeux, Réseau, Nettoyage, Disque, Applications, Moniteur, Overlay, Outils, Sauvegardes): beaucoup moins de défilement.

**Nouveautés**
- Applications > Mises à jour: liste des logiciels à mettre à jour, un par un ou tous d'un coup (winget).
- Applications > Services: choisir Auto / Manuel / Désactivé pour chaque service, annulable avec « Rétablir ». Les services essentiels (sécurité, Windows Update, réseau, son, UAC…) sont verrouillés.
- Réseau > Latence des jeux: temps de connexion et gigue vers Steam, Epic, Riot, Battle.net, EA, Ubisoft, Xbox, PlayStation, Discord, Twitch.
- Réseau > Wi-Fi: mots de passe des réseaux enregistrés, à afficher ou copier.
- Moniteur > Processus: ce qui consomme processeur et mémoire, avec bouton Fermer (processus système protégés).
- Outils > Fiche PC: processeur, carte graphique, barrettes de RAM, carte mère, BIOS, disques, Windows. Bouton Copier.
- Outils > Bloqueur de pubs: bloque 30 régies et traceurs via le fichier hosts, retirable à tout moment.
- Sauvegardes > Points de restauration: liste, création, ouverture de la restauration.
- Sauvegardes > Pilotes: copie de tous les pilotes dans Documents\optirust-pilotes.
- Overlay: raccourci « boost » (Shift+F9 par défaut) pour libérer la mémoire en jeu. L'alerte de température surveille aussi le processeur.

**Corrigé**
- Les commandes contenant des chemins entre guillemets échouaient sous Windows (tâches planifiées de télémétrie TEL-06, menu clic droit, Store, profils DNS…). Elles fonctionnent maintenant.

**Inclut aussi la 0.8.0** (jamais publiée à cause de ce bug)
- Fonctions Windows: .NET 3.5/4, Hyper-V, WSL, Bac à sable, NFS, composants anciens, OpenSSH, menu F8, sauvegarde du registre.
- Réglages: stockage réservé, assistant de stockage, dossiers plus rapides, menu clic droit de Windows 10, recherche du Store, réseau en veille, Logitech, fichiers .rdp, nouvel Outlook.
- Outils: réparer Windows Update, réparer winget, resynchroniser l'heure, panneaux de Windows.
- 50 applications à installer et ajout libre par identifiant winget.
