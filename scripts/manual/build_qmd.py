#!/usr/bin/env python3
"""Write docs/manual/manual.qmd: the user manual as English/French parallel text.

    scripts/manual/build_qmd.py [OUT.qmd]      (default: docs/manual/manual.qmd)

The text lives here, as English/French pairs; make-manual.sh runs this before rendering, so
edit the text here, not in manual.qmd. Each pair becomes a .parallel block (.source en on
the left, .trans fr on the right), the form used in the openscholar-proposal BeeWriter
project. French spacing (a narrow no-break space before : ; ? ! and inside « ») is added
here. Figures are numbered once per screenshot, the same number in both columns, and sized
from the screenshots in docs/manual/img so that each fits on a page.
"""
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.realpath(__file__))))

NNBSP = " "


def fr_typo(s):
    # narrow no-break space before ; : ? ! and inside guillemets (not in URLs or code)
    out = []
    for part in re.split(r"(`[^`]*`|<https?://[^>]+>|\]\([^)]*\))", s):
        if part.startswith("`") or part.startswith("<http") or part.startswith("]("):
            out.append(part)
            continue
        part = re.sub(r" ([:;?!])", NNBSP + r"\1", part)
        part = part.replace("« ", "«" + NNBSP).replace(" »", NNBSP + "»")
        out.append(part)
    return "".join(out)


def par(en, fr):
    return (f'::: {{.parallel layout-ncol="2"}}\n::: {{.source lang="en" dir="ltr"}}\n{en.strip()}\n:::\n\n'
            f'::: {{.trans lang="fr" dir="ltr"}}\n{fr_typo(fr.strip())}\n:::\n:::\n')


FIGN = [0]


def img(path, cap, width):
    return f"![{cap}](img/{path}){{width={width}}}"


IMGDIR = os.path.join(ROOT, "docs", "manual", "img")
COL_CM, MAX_H_CM = 12.4, 13.5   # a column on A4 landscape with 2 cm margins; height left for a figure


def fit(name):
    """Width (as % of the column) at which both language versions fit on a page with caption."""
    worst = 100
    for lang in ("en", "fr"):
        w, h = (int(x) for x in subprocess.run(["identify", "-format", "%w %h", f"{IMGDIR}/{name}-{lang}.png"],
                                                capture_output=True, text=True, check=True).stdout.split())
        worst = min(worst, int(100 * MAX_H_CM / (COL_CM * h / w)))
    return f"{max(40, min(100, worst))}%"


def fig(name, en_cap, fr_cap, width=None):
    width = width or fit(name)
    # one number per screenshot, shown in both columns (Typst's own numbering would count the
    # English and the French figure separately)
    FIGN[0] += 1
    n = FIGN[0]
    return par(img(f"{name}-en.png", f"Figure {n}: {en_cap}", width),
               img(f"{name}-fr.png", fr_typo(f"Figure {n} : {fr_cap}"), width))


def h(level, en, fr, ident=None):
    ref = f" {{#{ident}}}" if ident else ""
    return f"{'#' * level} {en} / {fr_typo(fr)}{ref}\n"


S = []
A = S.append

A(h(1, "About the app", "À propos de l’application", "sec-about"))
A(par("""
DSpace Upload is a small desktop app for putting scanned documents into a DSpace repository (version 7 or later) quickly, with little metadata, so that they are safe in the repository before anyone catalogues them. It also finds items in the repository that have no DOI and registers Crossref DOIs for theses whose metadata is complete.
""", """
DSpace Upload est une petite application de bureau pour déposer rapidement des documents numérisés dans un dépôt DSpace (version 7 ou ultérieure), avec peu de métadonnées, afin qu’ils soient en sécurité dans le dépôt avant d’être catalogués. Elle repère aussi les éléments du dépôt qui n’ont pas de DOI et enregistre des DOI Crossref pour les thèses et mémoires dont les métadonnées sont complètes.
"""))
A(par("""
The app has three tabs:

- **Login:** the login to the repository (Section [-@sec-login]).
- **Upload:** sends every PDF in a folder to a collection, one item per file (Section [-@sec-upload]).
- **Crossref DOI:** checks items against Crossref and registers DOIs (Section [-@sec-doi]).
""", """
L’application a trois onglets :

- **Connexion :** la connexion au dépôt (section [-@sec-login]).
- **Envoi :** téléverse chaque PDF d’un dossier dans une collection, un élément par fichier (section [-@sec-upload]).
- **DOI Crossref :** compare les éléments avec Crossref et enregistre des DOI (section [-@sec-doi]).
"""))
A(par("""
The interface is in English, French, Spanish, Portuguese, Swahili and Arabic. The screenshots in this manual were taken with the public DSpace test server (sandbox.dspace.org) and its demonstration account.
""", """
L’interface existe en anglais, français, espagnol, portugais, swahili et arabe. Les captures d’écran de ce manuel ont été faites avec le serveur DSpace public de test (sandbox.dspace.org) et son compte de démonstration.
"""))

A(h(1, "Installing and updating", "Installation et mises à jour", "sec-install"))
A(par("""
The installers are on the release page, <https://github.com/OpenDevEd/dspace-upload-app/releases/latest> (no GitHub account is needed):

- **Windows:** the file ending in `-setup.exe` (or the `.msi`). The installers are not yet code-signed, so Windows may warn about an unknown publisher: choose *More info*, then *Run anyway*.
- **Linux:** the `.AppImage` (make it executable and start it), or the `.deb` or `.rpm` package.
""", """
Les programmes d’installation se trouvent sur la page des versions, <https://github.com/OpenDevEd/dspace-upload-app/releases/latest> (aucun compte GitHub n’est nécessaire) :

- **Windows :** le fichier qui se termine par `-setup.exe` (ou le `.msi`). Les programmes d’installation ne sont pas encore signés ; Windows peut donc signaler un éditeur inconnu : choisissez *Informations complémentaires*, puis *Exécuter quand même*.
- **Linux :** le fichier `.AppImage` (rendez-le exécutable, puis lancez-le), ou le paquet `.deb` ou `.rpm`.
"""))
A(par("""
The Windows installer is small (about 2.5 MB), because the app uses the web view that is already part of Windows.
""", """
Le programme d’installation pour Windows est léger (environ 2,5 Mo), car l’application utilise le moteur web déjà intégré à Windows.
"""))
A(par("""
The app updates itself. When it starts, it checks for a newer version and, if there is one, shows **Update now** at the top of the window. One click downloads the signed update, installs it and restarts the app; this is not offered while an upload is running. **Check for updates**, next to the version number at the bottom of the window, does the same at any time. Next to it, **GitHub** opens the app’s page, where problems can be reported.
""", """
L’application se met à jour elle-même. Au démarrage, elle vérifie s’il existe une version plus récente et, le cas échéant, affiche **Mettre à jour** en haut de la fenêtre. Un clic télécharge la mise à jour signée, l’installe et redémarre l’application ; ce n’est pas proposé pendant un téléversement. **Rechercher des mises à jour**, à côté du numéro de version en bas de la fenêtre, fait de même à tout moment. À côté, **GitHub** ouvre la page de l’application, où l’on peut signaler un problème.
"""))

A(h(1, "The first start", "Le premier démarrage", "sec-first-start"))
A(par("""
On its first start, the app asks whether it may send usage data to its developers. Nothing is sent unless you choose **Yes, send usage data**. With **No, thanks**, the app sends nothing. The language menu is at the top right.
""", """
Au premier démarrage, l’application demande si elle peut envoyer des données d’utilisation à ses développeurs. Rien n’est envoyé tant que vous ne choisissez pas **Oui, envoyer les données d’utilisation**. Avec **Non, merci**, l’application n’envoie rien. Le menu des langues se trouve en haut à droite.
"""))
A(fig("01-consent", "The question on first start.", "La question du premier démarrage."))
A(par("""
If you agree, the app sends logins (the server and email address, never the password), each file’s path within the folder, its title, PDF properties and whether the upload worked (with the error message), a summary of each run, and the counts from each Check and Register run. It never sends the files themselves. The box **Enable telemetry** at the bottom of the window changes the choice at any time.
""", """
Si vous acceptez, l’application envoie les connexions (le serveur et l’adresse e-mail, jamais le mot de passe), le chemin de chaque fichier dans le dossier, son titre, les propriétés du PDF et le résultat du téléversement (avec le message d’erreur), un résumé de chaque session, ainsi que les décomptes de chaque vérification et de chaque enregistrement de DOI. Elle n’envoie jamais les fichiers eux-mêmes. La case **Activer la télémétrie**, en bas de la fenêtre, permet de changer ce choix à tout moment.
"""))

A(h(1, "Logging in", "Connexion", "sec-login"))
A(par("""
The **Login** tab holds the login form. The language menu is at the top right of the window, on every tab.
""", """
L’onglet **Connexion** contient le formulaire de connexion. Le menu des langues se trouve en haut à droite de la fenêtre, sur tous les onglets.
"""))
A(fig("02-login", "The Login tab, filled in for the public DSpace test server.", "L’onglet Connexion, rempli pour le serveur DSpace public de test."))
A(par("""
- **Language:** the app starts in the computer’s language if it is one of the six, and remembers your choice. Arabic is shown right to left.
- **Repository:** the address of the DSpace repository, starting with `https://`. The menu **Pick default…** beside it fills in a known server: **Université du Burundi** (the university’s repository), or **Use demo server** (DSpace’s public demonstration server and its published account, for trying the app with dummy files). The demonstration server is public and reset regularly: never put real documents there.
- **Email** and **Password:** your DSpace account.
- **Remember the password on this computer:** ticked, the DSpace and Crossref passwords are kept in the app’s settings file on this computer (Section [-@sec-files]), so you do not need to type them again. Untick it on a computer that other people use.
""", """
- **Langue :** l’application démarre dans la langue de l’ordinateur si c’est l’une des six, et retient votre choix. L’arabe s’affiche de droite à gauche.
- **Dépôt :** l’adresse du dépôt DSpace, qui commence par `https://`. Le menu **Choisir un réglage par défaut…** à côté remplit l’adresse d’un serveur connu : **Université du Burundi** (le dépôt de l’université) ou **Serveur de démonstration** (le serveur public de démonstration de DSpace et son compte publié, pour essayer l’application avec des fichiers fictifs). Ce serveur est public et remis à zéro régulièrement : n’y déposez jamais de vrais documents.
- **Adresse e-mail** et **Mot de passe :** votre compte DSpace.
- **Mémoriser le mot de passe sur cet ordinateur :** si la case est cochée, les mots de passe DSpace et Crossref sont conservés dans le fichier de réglages de l’application sur cet ordinateur (section [-@sec-files]), et vous n’avez pas à les retaper. Décochez-la sur un ordinateur partagé.
"""))
A(par("""
Each field marked (i) has a short note: click the (i) to show it, and again (or press Esc) to hide it.
""", """
Chaque champ marqué (i) a une courte note : cliquez sur le (i) pour l’afficher, puis de nouveau (ou appuyez sur Échap) pour la masquer.
"""))
FIGN[0] += 1
A(img("03-login-arabic.png", f"Figure {FIGN[0]}: The Login tab in Arabic, right to left / " + fr_typo(f"Figure {FIGN[0]} : L’onglet Connexion en arabe, de droite à gauche"), "45%") + "\n")
A(par("""
After **Log in**, the app goes to the tab you used last. The Login tab then shows who is logged in, with **Log out**. The repository address, email, collection and last folder are remembered for the next start.
""", """
Après **Se connecter**, l’application ouvre le dernier onglet utilisé. L’onglet Connexion indique alors qui est connecté, avec **Se déconnecter**. L’adresse du dépôt, l’adresse e-mail, la collection et le dernier dossier sont retenus pour le prochain démarrage.
"""))
A(fig("06-logged-in", "The Login tab after logging in.", "L’onglet Connexion après la connexion."))

A(h(1, "Uploading files", "Téléversement des fichiers", "sec-upload"))
A(h(2, "Choosing the collection and folder", "Choisir la collection et le dossier"))
A(par("""
On the **Upload** tab:

1. Choose the **Collection**. The list shows the collections your account may submit to. The collection’s access rules apply to the new items: a private collection gives private items.
2. Click **Choose folder…** and choose the folder with the scans. Subfolders are included.
3. Leave **PDF extension only** ticked to upload only files whose names end in `.pdf`. Unticked, every file is uploaded. Hidden and system files (such as `Thumbs.db` and `desktop.ini`) are always skipped.

The app then counts the files and says how many are in the folder, how many are already in the collection, and how many it will upload.
""", """
Dans l’onglet **Envoi** :

1. Choisissez la **Collection**. La liste montre les collections dans lesquelles votre compte peut déposer. Les règles d’accès de la collection s’appliquent aux nouveaux éléments : une collection privée donne des éléments privés.
2. Cliquez sur **Choisir un dossier…** et choisissez le dossier des numérisations. Les sous-dossiers sont inclus.
3. Laissez **Extension PDF uniquement** cochée pour ne téléverser que les fichiers dont le nom se termine par `.pdf`. Décochée, tous les fichiers sont téléversés. Les fichiers cachés et les fichiers système (comme `Thumbs.db` et `desktop.ini`) sont toujours ignorés.

L’application compte alors les fichiers et indique combien se trouvent dans le dossier, combien sont déjà dans la collection et combien elle va téléverser.
"""))
A(fig("04-upload-ready", "The Upload tab, ready to upload two files.", "L’onglet Envoi, prêt à téléverser deux fichiers."))
A(h(2, "Starting and stopping", "Démarrer et arrêter"))
A(par("""
Click **Start upload**. Each file becomes one item in the collection. The progress bar and the list below it show each file as it goes, with its handle once it is in the repository. Below the bar, the app shows the upload speed, averaged over the last 2 minutes (in the first 2 minutes, since the start), and an estimate of when the run will finish. Files skipped because they are already in the collection do not count towards the speed.
""", """
Cliquez sur **Démarrer le téléversement**. Chaque fichier devient un élément de la collection. La barre de progression et la liste en dessous montrent chaque fichier au fur et à mesure, avec son handle (identifiant) une fois qu’il est dans le dépôt. Sous la barre, l’application affiche le débit, en moyenne sur les 2 dernières minutes (pendant les 2 premières minutes, depuis le début), et une estimation de l’heure de fin. Les fichiers ignorés parce qu’ils sont déjà dans la collection ne comptent pas dans le débit.
"""))
A(fig("05-upload-finished", "The upload has finished.", "Le téléversement est terminé."))
A(par("""
**Stop** interrupts the file being sent and stops the run. Starting again later continues where it left off: files already in the collection are skipped. You can close the app, or lose the connection, and run the same folder again later.
""", """
**Arrêter** interrompt le fichier en cours d’envoi et arrête la session. Relancer plus tard reprend là où l’on s’était arrêté : les fichiers déjà dans la collection sont ignorés. Vous pouvez fermer l’application, ou perdre la connexion, et relancer le même dossier plus tard.
"""))
A(h(2, "What each item contains", "Contenu de chaque élément"))
A(par("""
The app records little about each file, so that the scans are safe in the repository quickly. Cataloguing comes later, in DSpace.

- **Title:** the file name without its extension.
- **Description:** when the file was last changed, its path within the folder, and a short tag of the app’s version (such as `DSU0.4.5`).
- **PDF properties:** if the scanning team typed the year into the PDF’s *Subject* and the faculty into its *Keywords* (in the PDF reader’s document properties), the app keeps them: the year becomes the date issued (for an academic year such as 2014–2015, the later year), the keywords become the subject, and both are added to the description as written. This matters because DSpace rewrites PDFs when they are downloaded (it adds a cover page), which drops these properties.
- **Placeholders:** if the collection’s submission form requires a date issued or a type that the file does not give, the app fills in the placeholder `2211` (an impossible year) or `Other`. Search the repository for 2211 to find these items and correct them.
""", """
L’application enregistre peu de choses sur chaque fichier, afin que les numérisations soient vite en sécurité dans le dépôt. Le catalogage se fait ensuite, dans DSpace.

- **Titre :** le nom du fichier, sans son extension.
- **Description :** la date de dernière modification du fichier, son chemin dans le dossier et une courte mention de la version de l’application (par exemple `DSU0.4.5`).
- **Propriétés du PDF :** si l’équipe de numérisation a saisi l’année dans le *Sujet* du PDF et la faculté dans ses *Mots-clés* (dans les propriétés du document du lecteur PDF), l’application les conserve : l’année devient la date de publication (pour une année académique comme 2014–2015, la seconde année), les mots-clés deviennent le sujet, et les deux sont ajoutés tels quels à la description. C’est important, car DSpace réécrit les PDF au téléchargement (il ajoute une page de couverture), ce qui supprime ces propriétés.
- **Valeurs provisoires :** si le formulaire de dépôt de la collection exige une date de publication ou un type que le fichier ne fournit pas, l’application inscrit la valeur provisoire `2211` (une année impossible) ou `Other`. Cherchez 2211 dans le dépôt pour retrouver ces éléments et les corriger.
"""))
A(h(2, "Files already in the collection", "Fichiers déjà dans la collection"))
A(par("""
When you click **Start upload**, the app first checks the whole repository, not only the chosen collection, which takes a few minutes. Once an item has been described it is usually moved to another collection, and the same folder uploaded again would make duplicates. If some files seem to be there already, in other collections, the app says how many and asks whether to skip them (**Skip them**, recommended) or upload them anyway. Skipped files are listed as *already in the repository (another collection)*.

Before uploading, the app reads what is already in the collection:

- A file that is already there, with its file, is skipped.
- An item that is there without its file (because an earlier upload broke off) gets its file, and keeps its handle.
- A file that has changed since it was uploaded is reported and not uploaded again. Replacing a file in the repository is left to a person.

Records that were not made by this app are never changed.
""", """
Quand vous cliquez sur **Démarrer le téléversement**, l’application vérifie d’abord tout le dépôt, pas seulement la collection choisie, ce qui prend quelques minutes. Une fois décrit, un élément est généralement déplacé vers une autre collection, et le même dossier téléversé de nouveau créerait des doublons. Si certains fichiers semblent déjà présents, dans d’autres collections, l’application indique leur nombre et demande s’il faut les ignorer (**Les ignorer**, recommandé) ou les téléverser quand même. Les fichiers ignorés sont indiqués comme *déjà dans le dépôt (autre collection)*.

Avant de téléverser, l’application lit ce qui se trouve déjà dans la collection :

- Un fichier déjà présent, avec son fichier, est ignoré.
- Un élément présent sans son fichier (parce qu’un téléversement précédent a été interrompu) reçoit son fichier et garde son handle.
- Un fichier modifié depuis son téléversement est signalé et n’est pas téléversé de nouveau. Le remplacement d’un fichier dans le dépôt est laissé à une personne.

Les notices qui n’ont pas été créées par cette application ne sont jamais modifiées.
"""))
A(h(2, "When something goes wrong", "En cas de problème"))
A(par("""
- **Temporary problems** (a lost connection, a slow or busy server) are retried after 15 seconds, 1 minute and 3 minutes. Files that still fail get a second try at the end of the run.
- **Permanent problems** (for example, no permission) are not retried; the list shows the error.
- **Files too large for the server:** the web server in front of a repository often accepts files only up to a size its administrator sets, smaller than DSpace’s own limit (512 MB). Larger files are listed as too large, with their size; the administrator can raise the limit (for the nginx web server, the setting `client_max_body_size`).
- **A failed upload leaves nothing half-made:** the app removes the unfinished item, or finishes it on the next attempt.
- **Login:** an expired login (after about 30 minutes) is renewed during long runs without asking.

Running the same folder again retries whatever is still missing.
""", """
- **Les problèmes temporaires** (connexion perdue, serveur lent ou surchargé) sont retentés après 15 secondes, 1 minute et 3 minutes. Les fichiers encore en échec ont un second essai à la fin de la session.
- **Les problèmes permanents** (par exemple, une autorisation manquante) ne sont pas retentés ; la liste affiche l’erreur.
- **Fichiers trop volumineux pour le serveur :** le serveur web placé devant un dépôt n’accepte souvent les fichiers que jusqu’à une taille fixée par son administrateur, inférieure à la limite de DSpace lui-même (512 Mo). Les fichiers plus volumineux sont indiqués comme trop volumineux, avec leur taille ; l’administrateur peut relever la limite (pour le serveur web nginx, le réglage `client_max_body_size`).
- **Un téléversement en échec ne laisse rien d’inachevé :** l’application supprime l’élément inachevé, ou le termine à la tentative suivante.
- **Connexion :** une connexion expirée (après environ 30 minutes) est renouvelée sans rien demander pendant les longues sessions.

Relancer le même dossier retente tout ce qui manque encore.
"""))
A(h(2, "The ledger in the folder", "Le journal dans le dossier"))
A(par("""
The app writes a file called `.dspace-upload-ledger.jsonl` into the folder (so the folder must be writable). It has one line for every attempt: the file, its size and date, what happened, and, for uploaded files, the handle and the repository’s checksum. The file name starts with a dot, so most file managers hide it. The app uses it to continue an interrupted run; you can open it in a text editor to see what was uploaded.
""", """
L’application écrit un fichier nommé `.dspace-upload-ledger.jsonl` dans le dossier (qui doit donc être accessible en écriture). Il contient une ligne par tentative : le fichier, sa taille et sa date, le résultat et, pour les fichiers téléversés, le handle et la somme de contrôle du dépôt. Son nom commence par un point, si bien que la plupart des gestionnaires de fichiers le masquent. L’application s’en sert pour reprendre une session interrompue ; vous pouvez l’ouvrir dans un éditeur de texte pour voir ce qui a été téléversé.
"""))

A(h(1, "Registering DOIs with Crossref", "Enregistrement de DOI auprès de Crossref", "sec-doi"))
A(par("""
The **Crossref DOI** tab finds items in the repository that have no DOI and registers Crossref DOIs for theses. It works through the repository’s normal interface: nothing has to be changed on the DSpace server. The institution needs a Crossref membership (with its DOI prefix and a Crossref login).
""", """
L’onglet **DOI Crossref** repère les éléments du dépôt qui n’ont pas de DOI et enregistre des DOI Crossref pour les thèses et mémoires. Il passe par l’interface normale du dépôt : rien n’est à modifier sur le serveur DSpace. L’établissement doit être membre de Crossref (avec son préfixe DOI et un identifiant Crossref).
"""))
A(h(2, "Crossref settings", "Réglages Crossref"))
A(par("""
The **Crossref settings** are at the top of the tab, always in view, so that you can see which system and prefix you are using. Their box has a blue edge on the test system and a red one on the live system. Fill in:

- **Test system** or **Live system.** On Crossref’s test system (`test.crossref.org`), nothing is published and DSpace is not changed: use it first. On the live system, DOIs are registered for good and added to the items in DSpace.
- **DOI prefix:** the institution’s prefix, such as `10.12345`.
- **Start of the DOI suffix:** a short code for the repository. DOIs then have the form `10.12345/dub.1095`, where 1095 is the number at the end of the item’s handle. Registering an item again updates its record; it never makes a second DOI.
- **Crossref username** and **Crossref password:** the institution’s Crossref login. A personal Crossref account is written as `email/role`.
- **Depositor name** and **Depositor email:** who is sending the records (Crossref writes to this address about problems).
- **Institution:** the name of the university, used in the thesis records.

Click **Save**. The settings are kept on this computer (Section [-@sec-files]).
""", """
Les **Réglages Crossref** se trouvent en haut de l’onglet, toujours visibles, pour que vous voyiez quel système et quel préfixe vous utilisez. Leur cadre a un bord bleu sur le système de test et un bord rouge sur le système réel. Remplissez :

- **Système de test** ou **Système réel.** Sur le système de test de Crossref (`test.crossref.org`), rien n’est publié et DSpace n’est pas modifié : commencez par lui. Sur le système réel, les DOI sont enregistrés définitivement et ajoutés aux éléments dans DSpace.
- **Préfixe DOI :** le préfixe de l’établissement, par exemple `10.12345`.
- **Début du suffixe DOI :** un code court pour le dépôt. Les DOI ont alors la forme `10.12345/dub.1095`, où 1095 est le nombre à la fin du handle de l’élément. Enregistrer de nouveau un élément met à jour sa notice ; cela ne crée jamais de second DOI.
- **Nom d’utilisateur Crossref** et **Mot de passe Crossref :** l’identifiant Crossref de l’établissement. Un compte Crossref personnel s’écrit `e-mail/rôle`.
- **Nom du déposant** et **E-mail du déposant :** qui envoie les notices (Crossref écrit à cette adresse en cas de problème).
- **Établissement :** le nom de l’université, utilisé dans les notices de thèses.

Cliquez sur **Enregistrer les réglages**. Les réglages sont conservés sur cet ordinateur (section [-@sec-files]).
"""))
A(fig("07-crossref-settings", "Crossref settings, with example values.", "Réglages Crossref, avec des valeurs d’exemple."))
A(h(2, "Check", "Vérifier"))
A(par("""
**Check** changes nothing, in Crossref or in DSpace. Choose the collection (or the whole repository) and which items (all, articles only, or theses only), then click **Check**. The app lists each item with one of these results (the first two only if **Search Crossref for the same title first** is ticked):

- **found in Crossref:** very likely the same work, with its DOI and Crossref’s details (such as the journal, volume and pages);
- **possibly in Crossref:** similar, to be checked by hand;
- **not in Crossref**, or **no DOI in DSpace (Crossref not searched)**, for articles;
- **ready for a DOI**, or **missing** (with the fields still missing), for theses;
- **uploaded, not catalogued yet:** items uploaded by this app that have no author yet, whose title is still the file name;
- **already has a DOI.**

**Save report (CSV)** saves the full list as a spreadsheet file.

**Search Crossref for the same title first** is unticked every time the app starts. If you tick it, the app searches Crossref by title and first author for each item without a DOI, and Register skips every thesis with a similar title there, even if it is only possibly the same work. Leave it unticked if duplicates, and theses with a DOI from elsewhere, are dealt with before items reach DSpace. The app always checks whether a DOI already in DSpace, or the one a thesis would get, is registered.

For theses that already have a DOI under your prefix, Check also compares the record at Crossref with DSpace, and lists one that differs as *Crossref record out of date*, with what differs. **Update Crossref records** puts these right (see below).
""", """
**Vérifier** ne modifie rien, ni dans Crossref ni dans DSpace. Choisissez la collection (ou tout le dépôt) et les éléments (tous, articles seulement, ou thèses et mémoires seulement), puis cliquez sur **Vérifier**. L’application indique pour chaque élément l’un de ces résultats (les deux premiers seulement si **Chercher d’abord le même titre dans Crossref** est cochée) :

- **trouvé dans Crossref :** très probablement la même œuvre, avec son DOI et les informations de Crossref (comme la revue, le volume et les pages) ;
- **peut-être dans Crossref (à vérifier) :** semblable, à vérifier à la main ;
- **absent de Crossref**, ou **pas de DOI dans DSpace (Crossref non consulté)**, pour les articles ;
- **prêt pour un DOI**, ou **manque** (avec les champs encore manquants), pour les thèses ;
- **envoyé, pas encore catalogué :** éléments téléversés par cette application, encore sans auteur, dont le titre est toujours le nom du fichier ;
- **a déjà un DOI.**

**Enregistrer le rapport (CSV)** enregistre la liste complète dans un fichier de tableur.

**Chercher d’abord le même titre dans Crossref** est décochée à chaque démarrage de l’application. Si vous la cochez, l’application cherche dans Crossref, par titre et premier auteur, chaque élément sans DOI, et Enregistrer ignore toute thèse dont un titre semblable s’y trouve, même si ce n’est que peut-être la même œuvre. Laissez-la décochée si les doublons, et les thèses qui ont un DOI attribué ailleurs, sont traités avant l’arrivée des éléments dans DSpace. L’application vérifie toujours si un DOI déjà dans DSpace, ou celui qu’une thèse recevrait, est enregistré.

Pour les thèses qui ont déjà un DOI sous votre préfixe, Vérifier compare aussi la notice de Crossref avec DSpace, et signale une notice qui diffère comme *notice Crossref à mettre à jour*, avec ce qui diffère. **Mettre à jour les notices Crossref** les corrige (voir plus bas).
"""))
A(fig("08-crossref-check", "The results of a Check of a collection.", "Les résultats d’une vérification d’une collection."))
A(h(2, "Register", "Enregistrer des DOI"))
A(par("""
**Register DOIs** gives DOIs to theses that:

- are marked as a thesis or mémoire in the repository (the type field);
- are public (not private, withdrawn or waiting for review);
- have a title, at least one author (a person’s name), a real year (not the placeholder 2211), and a handle;
- are not already known to Crossref (only if **Search Crossref for the same title first** is ticked).
""", """
**Enregistrer des DOI** attribue des DOI aux thèses et mémoires qui :

- sont indiqués comme thèse ou mémoire dans le dépôt (le champ type) ;
- sont publics (ni privés, ni retirés, ni en attente de validation) ;
- ont un titre, au moins un auteur (le nom d’une personne), une vraie année (pas la valeur provisoire 2211) et un handle ;
- ne sont pas déjà connus de Crossref (seulement si **Chercher d’abord le même titre dans Crossref** est cochée).
"""))
A(par("""
Set **Theses to register, at most** to the number to register in this run, then click **Register DOIs**. The heading above the results says which system is used. The app sends the theses to Crossref in batches of 20 and waits for Crossref’s answer, which can take a few minutes. On the live system, the app asks for confirmation first, and adds each DOI that Crossref accepts to the item in DSpace (this needs an account that may edit the items).
""", """
Indiquez dans **Thèses à enregistrer, au plus** le nombre à enregistrer lors de cette session, puis cliquez sur **Enregistrer des DOI**. Le titre au-dessus des résultats indique le système utilisé. L’application envoie les thèses à Crossref par lots de 20 et attend la réponse de Crossref, ce qui peut prendre quelques minutes. Sur le système réel, l’application demande d’abord confirmation, puis ajoute chaque DOI accepté par Crossref à l’élément dans DSpace (il faut pour cela un compte autorisé à modifier les éléments).
"""))
A(par("""
**Stop** sends nothing more; a batch that has already been sent cannot be called back. If Crossref has not finished with a batch, the theses are listed as pending: registering again later is safe.

Start with the test system and a limit of one or two theses. Check the results, then switch to the live system.

Articles, books and other types are checked but not registered. A repository copy of an article that the publisher has already given a DOI must not get a second one.
""", """
**Arrêter** n’envoie plus rien ; un lot déjà envoyé ne peut pas être rappelé. Si Crossref n’a pas fini de traiter un lot, les thèses sont indiquées en attente : les enregistrer de nouveau plus tard ne pose pas de problème.

Commencez par le système de test et une limite d’une ou deux thèses. Vérifiez les résultats, puis passez au système réel.

Les articles, livres et autres types sont vérifiés mais pas enregistrés. La copie d’un article dans le dépôt, auquel l’éditeur a déjà attribué un DOI, ne doit pas en recevoir un second.
"""))
A(h(2, "Update Crossref records", "Mettre à jour les notices Crossref"))
A(par("""
Use **Update Crossref records** after the metadata of theses that already have a DOI has been corrected in DSpace, for example when an author was missing. The app compares the record at Crossref with DSpace (every author, the title, the year, the landing page and the abstract). DSpace counts as right: on the live system, a record that differs is sent again with the same DOI, and listed as *Crossref record updated*. **Records to update, at most** limits how many are sent in one run.

Update never creates a DOI and never changes DSpace. On the test system it only lists the differences.
""", """
Utilisez **Mettre à jour les notices Crossref** après avoir corrigé dans DSpace les métadonnées de thèses qui ont déjà un DOI, par exemple lorsqu’un auteur manquait. L’application compare la notice de Crossref avec DSpace (chaque auteur, le titre, l’année, la page d’accueil et le résumé). DSpace fait foi : sur le système réel, une notice qui diffère est renvoyée avec le même DOI, et indiquée comme *notice Crossref mise à jour*. **Notices à mettre à jour, au plus** limite le nombre envoyé en une fois.

Cette fonction ne crée jamais de DOI et ne modifie jamais DSpace. Sur le système de test, elle signale seulement les différences.
"""))

A(h(1, "Where the app keeps its files", "Où l’application garde ses fichiers", "sec-files"))
A(par("""
- **Settings** (the login and the Crossref settings, including the passwords if they are remembered): `prefs.json`, readable only by your own account. On Windows it is in `%LOCALAPPDATA%\\org.opendeved.dspaceupload`; on Linux in `~/.config/org.opendeved.dspaceupload`.
- **Crossref records** (the reports of each Check and Register run, the list of registrations, and each batch sent to Crossref with Crossref’s answer): in the app’s data folder, `%APPDATA%\\org.opendeved.dspaceupload` on Windows and `~/.local/share/org.opendeved.dspaceupload` on Linux.
- **Upload ledger:** in each uploaded folder (Section [-@sec-upload]).
""", """
- **Réglages** (la connexion et les réglages Crossref, y compris les mots de passe s’ils sont mémorisés) : `prefs.json`, lisible uniquement par votre propre compte. Sous Windows, il se trouve dans `%LOCALAPPDATA%\\org.opendeved.dspaceupload` ; sous Linux, dans `~/.config/org.opendeved.dspaceupload`.
- **Traces Crossref** (les rapports de chaque vérification et de chaque enregistrement, la liste des enregistrements, et chaque lot envoyé à Crossref avec la réponse de Crossref) : dans le dossier de données de l’application, `%APPDATA%\\org.opendeved.dspaceupload` sous Windows et `~/.local/share/org.opendeved.dspaceupload` sous Linux.
- **Journal des téléversements :** dans chaque dossier téléversé (section [-@sec-upload]).
"""))

A(h(1, "Keyboard and command line", "Clavier et ligne de commande", "sec-keyboard"))
A(par("""
Keyboard shortcuts exist only for actions that cannot do harm:

- **Ctrl+1, Ctrl+2, Ctrl+3:** the Login, Upload and Crossref DOI tabs (⌘ instead of Ctrl on a Mac).
- **Ctrl+O:** choose a folder.
- **Esc:** close an (i) note.

Start upload, Register and Stop have no shortcut, so that a stray key cannot start or stop a run.
""", """
Les raccourcis clavier n’existent que pour des actions sans risque :

- **Ctrl+1, Ctrl+2, Ctrl+3 :** les onglets Connexion, Envoi et DOI Crossref (⌘ au lieu de Ctrl sur un Mac).
- **Ctrl+O :** choisir un dossier.
- **Échap :** fermer une note (i).

Démarrer le téléversement, Enregistrer des DOI et Arrêter n’ont pas de raccourci, pour qu’une touche pressée par erreur ne puisse pas lancer ni arrêter une session.
"""))
A(par("""
The app can be started with a folder already chosen, for example by dropping the folder on the app’s icon in Windows, or from a command line:

`dspace-upload-app [--test] [--folder FOLDER]`

- `--folder FOLDER` opens the app with that folder chosen and locked, so nothing else can be uploaded in that session.
- `--test` starts a test session: Crossref’s live system cannot be chosen, and a yellow bar says so.
""", """
L’application peut être lancée avec un dossier déjà choisi, par exemple en déposant le dossier sur l’icône de l’application sous Windows, ou en ligne de commande :

`dspace-upload-app [--test] [--folder DOSSIER]`

- `--folder DOSSIER` ouvre l’application avec ce dossier choisi et verrouillé : rien d’autre ne peut être téléversé pendant cette session.
- `--test` lance une session de test : le système réel de Crossref ne peut pas être choisi, et une barre jaune le signale.
"""))

A(h(1, "Getting help", "Obtenir de l’aide", "sec-help"))
A(par("""
Problems and suggestions are welcome as an issue on the app’s GitHub page, <https://github.com/OpenDevEd/dspace-upload-app/issues>, or through **GitHub** at the bottom of the app’s window. Please say which version you use (shown at the bottom of the window), what you did, and what the app showed.
""", """
Les problèmes et suggestions sont les bienvenus sous forme de ticket sur la page GitHub de l’application, <https://github.com/OpenDevEd/dspace-upload-app/issues>, ou via **GitHub** en bas de la fenêtre de l’application. Indiquez la version utilisée (affichée en bas de la fenêtre), ce que vous avez fait et ce que l’application a affiché.
"""))

head = """---
# Generated by scripts/manual/build_qmd.py: edit the text there, not here.
title: "DSpace Upload: user manual / manuel d’utilisation"
subtitle: "Version 0.4.1"
lang: en-GB
---

"""
out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "docs", "manual", "manual.qmd")
with open(out, "w", encoding="utf-8") as f:
    f.write(head + "\n".join(S))
print("written", out)
