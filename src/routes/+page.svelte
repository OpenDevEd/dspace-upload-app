<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { open, save, ask } from "@tauri-apps/plugin-dialog";
  import { check, type Update } from "@tauri-apps/plugin-updater";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { getVersion } from "@tauri-apps/api/app";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { onMount } from "svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";

  type Collection = { uuid: string; name: string };
  type Account = { name: string; email: string; base: string; collections: Collection[] };
  type Scan = { total: number; done: number; todo: { rel: string; size: number }[]; bytes_todo: number };
  type Progress = {
    index: number; total: number; file: string; status: string;
    handle: string | null; archived: boolean; error: string | null; seconds: number;
    bytes_done: number; bytes_total: number;
  };

  // UI text in English and French. Default: the system language (French if it starts with "fr"),
  // then whatever was chosen last. Server error details are shown as the server sends them.
  const NB = "\u00a0"; // no-break space before French : ; ? !
  const T = {
    en: {
      lead: "Uploads the PDFs in a folder (or, with PDF extension only unticked, every file) to a DSpace collection. Each item gets the file name as its title and the file's modification time as its description. For a PDF, the year and the faculty typed into its document properties (Subject and Keywords) are kept as well. If the collection's form requires a date and a type, they are set to 2211 and \"Other\" as placeholders, to be corrected later.",
      repository: "Repository", email: "Email", password: "Password",
      login: "Log in", connecting: "Connecting…", ub: "Université du Burundi", pickDefault: "Pick default…", demo: "Use demo server",
      // the item types in Check and Register, and the colon after a value (French: a narrow no-break space before it)
      kindNames: {"thesis": "thesis", "thesis?": "thesis?", "article": "article", "other": "other type", "unknown": "no type"} as Record<string, string>,
      colon: ": ",
      demoHint: "The demo server (demo.dspace.org) is public and reset regularly: try it with dummy files only, never real documents.",
      loggedInAs: "Logged in as", logout: "Log out", collection: "Collection",
      chooseFolder: "Choose folder…", noFolder: "No folder chosen",
      inFolder: (n: number) => `${n} files in the folder`, already: (n: number) => `${n} already uploaded`,
      toUpload: (n: number) => `${n} to upload`,
      start: "Start upload", stop: "Stop",
      pause: "Pause", resume: "Resume upload",
      pausedNote: (when: string, n: number) => `Upload paused (${when}): ${n} files left.`,
      interruptedNote: (when: string, n: number) => `Upload interrupted (${when}), as the app was closed: ${n} files left.`,
      nOfM: (i: number, n: number) => `${i} of ${n}:`,
      uploadedN: (n: number) => `${n} uploaded`, failedN: (n: number) => `, ${n} failed`,
      tooLarge: (size: string) => `too large for the repository’s web server (${size}). Its administrator can raise the limit (nginx: client_max_body_size).`,
      speedWindow: (rate: string) => `Speed: ${rate} (average over the last 2 minutes)`, speedStart: (rate: string) => `Speed: ${rate} (average since the start)`,
      eta: (d: string, at: string) => `About ${d} left: finishing around ${at}`, etaSoon: (at: string) => `Finishing in less than a minute, around ${at}`, unitH: "h", unitMin: "min",
      bytesOf: (a: string, b: string) => `${a} of ${b}`, noHandle: "(no handle)",
      noCollections: "Logged in, but this account cannot submit to any collection. Ask the repository administrator for submit (or collection-admin) rights.",
      checking: "Checking what is already in the collection…", exists: "already in the collection", awaiting: "awaiting review",
      checkingRepo: "Checking the whole repository for files already there… (a few minutes)", existsElsewhere: "already in the repository (another collection)",
      elsewhereAsk: (n: number, m: number, ex: string) => `${n} of the ${m} files to upload seem to be in the repository already, in other collections (for example after they were described): ${ex}. Skip them? Uploading them again would make duplicates.`,
      skipThem: "Skip them", uploadAnyway: "Upload them anyway",
      retrying: "Temporary problem, retrying:", repaired: "file added to the existing item",
      secondPass: "Trying the failed files once more in a minute…",
      finished: "Finished.", stopped: "Paused. Resume continues where it left off, also after the app has been closed.",
      stopping: "Pausing after the current file…",
      loginFailed: "Login failed: check the email address and password.",
      connectFailed: "Could not reach the repository: check the address and the internet connection.",
      details: "Details",
      updateAvailable: (v: string) => `Version ${v} is available.`, updateNow: "Update now",
      updating: (pct: number) => `Downloading the update… ${pct}%`, updateAfterRun: "You can update when the upload, Check or Register has finished.",
      updateFailed: "The update could not be installed:", version: "Version",
      checkUpdates: "Check for updates", checkingUpdates: "Checking…", upToDate: "You have the latest version.",
      checkFailed: "Could not check for updates:",
      telemetry: "Enable telemetry",
      telemetryHint: "Sends usage data to the app's developers (Open Development and Education): logins (server and email, never the password), the folder's name, file names, titles, PDF properties, upload success and failure with the error messages, and DOI checks and registrations with their error messages and the Crossref settings (never the Crossref password). Never the files themselves.",
      consentTitle: "Help improve DSpace Upload and let us support you if needed",
      consentLead: "May the app send usage data? This helps us see whether uploads work, and fix problems sooner.",
      consentYes: "Yes, send usage data", consentNo: "No, thanks",
      consentNote: "You can change this at any time with the box at the bottom of the window.",
      remember: "Remember the password on this computer",
      tabLogin: "Login",
      loginFirst: "Log in first.",
      tabUpload: "Upload",
      tabDoi: "Crossref DOI",
      doiLead: "Find items without a DOI (Check: changes nothing). Then register DOIs for theses whose metadata is complete (Register). Try Register on Crossref's test system first.",
      crSettings: "Crossref settings",
      crTest: "Test system (test.crossref.org): nothing is published and DSpace is not changed",
      crLive: "Live system: DOIs are registered and added to the items in DSpace",
      crPrefix: "DOI prefix",
      crStem: "Start of the DOI suffix",
      crUser: "Crossref username",
      crPassword: "Crossref password",
      crDepositor: "Depositor name",
      crEmail: "Depositor email",
      crInstitution: "Institution (for theses)",
      save: "Save",
      saved: "Saved.",
      scope: "Items in",
      wholeRepo: "the whole repository",
      kinds: "Which items",
      kAll: "All",
      kArticles: "Articles only",
      kTheses: "Theses only",
      check: "Check",
      register: "Register DOIs",
      atMost: "at most",
      saveReport: "Save report (CSV)",
      settingsMissing: "Fill in and save the Crossref settings first.",
      depositing: "Sending to Crossref…",
      waitingCr: "Waiting for Crossref's result (this can take a few minutes)…",
      st_has_doi: "already has a DOI",
      st_match: "found in Crossref",
      st_possible: "possibly in Crossref (check by hand)",
      st_none: "not in Crossref",
      st_ready: "ready for a DOI",
      st_not_ready: "missing",
      st_unsupported: "type not supported yet",
      st_lookup_failed: "Crossref lookup failed",
      st_registered: "DOI registered",
      st_test_ok: "accepted by the test system",
      st_failed: "failed",
      st_pending: "Crossref has not finished",
      update: "Update Crossref records", updLimit: "Records to update, at most", updateOn: "Update records on",
      st_updated: "Crossref record updated", st_outdated: "Crossref record out of date",
      iUpdate: "For theses that already have a DOI under your prefix in DSpace, the app compares the record at Crossref with DSpace (authors, title, year, landing page, abstract). DSpace counts as right: on the live system, a record that differs is sent again with the same DOI, at most this many per run. No new DOIs are made and DSpace is not changed. On the test system the differences are only listed. Check lists them too.",
      confirmUpdate: (n: number) => `Send up to ${n} corrected records to the live Crossref system? Each replaces the record Crossref holds with the metadata in DSpace. No new DOIs are made.`,
      searchTitles: "Search Crossref for the same title first", st_not_searched: "no DOI in DSpace (Crossref not searched)",
      iSearchTitles: "For items without a DOI, the app searches Crossref by title and first author. Register then skips every thesis with a similar title there, also when it is only possibly the same work. Leave this unticked if duplicates and DOIs from elsewhere are dealt with before items reach DSpace. Whether a DOI already in DSpace, or the one an item would get, is registered is always checked. Unticked at every start.",
      confirmNoSearch: "Crossref will not be searched for the same titles first.",
      regLimit: "Theses to register, at most",
      checkNote: "Check: nothing is changed, in Crossref or in DSpace.",
      registerOn: "Register on",
      st_uncatalogued: "uploaded, not catalogued yet (no author; the title is the file name)",
      st_unknown_type: "no dc.type, and not recognisable as a thesis",
      crExample: (d: string) => `DOIs will look like ${d}`,
      itemNofM: (i: number, n: number) => `Item ${i} of ${n}`,
      confirmLive: (n: number) => `Register up to ${n} DOIs on the live Crossref system, and add them to the items in DSpace? DOIs are permanent.`,
      moreInfo: "More information",
      iRepository: "The address of the DSpace repository, as you open it in a browser, for example https://repository.ub.edu.bi. The app adds /server/api itself.",
      iRemember: "The DSpace and Crossref passwords are saved in the app's settings file on this computer, readable only by your user account. Leave this unticked on a shared computer: the Crossref password is then kept only until the app closes.",
      iCollection: "Only the collections this account may submit to are listed. If one is missing, ask the repository administrator for submit rights.",
      iFolder: "Every file in the folder and its subfolders is uploaded; hidden and system files (Thumbs.db, desktop.ini, ~$ files) are skipped. Each item's description records which file it came from, and the app keeps a list of what it has uploaded (.dspace-upload-ledger.jsonl, in the folder, which must be writable), so no file is uploaded twice and you can stop and start again at any time. A file changed since it was uploaded is reported, not uploaded again.",
      iCrSystem: "Use the test system first: it checks the records as the live system would, but publishes nothing and does not change DSpace. Switch to the live system only after a test run has succeeded.",
      iCrPrefix: "Your organisation's DOI prefix, given by Crossref with membership. It starts with 10. (for example 10.12345).",
      iCrStem: "The start of each DOI after the prefix, to keep these DOIs apart from others under the same prefix. The item's handle number is added: prefix/start.number. A DOI registered on the live system cannot be changed.",
      iCrUser: "The login for Crossref's deposit system. For a role account, the role name. For a personal account, your email, a slash and the role: me@example.org/myrole.",
      iCrDepositor: "Who sends the records (a person or the library), as Crossref shows it in its reports.",
      iCrEmail: "Crossref sends the result of every batch to this address, including any errors.",
      iCrInstitution: "The awarding institution, written into every thesis record. The faculty or institute in the item's dc.publisher is added as the department.",
      iScope: "The whole repository, or one of the collections this account may submit to.",
      iKinds: "The kind comes from the item's dc.type; without one, \"thesis?\" is a guess from the title. All kinds can be looked up in Crossref; only theses whose dc.type says so can be registered at the moment.",
      iCheck: "Check lists the items with and without a DOI and what theses still lack. If the title search is ticked, it also looks up every item without a DOI in Crossref, by title, authors and year. It writes a report you can save as CSV. \"Found in Crossref\" means a close match: the work probably has a DOI from its publisher already.",
      iRegLimit: "Register sends at most this many theses per run, in batches of 20, and waits for Crossref's answer to each batch (usually a few minutes). Theses that lack an author, year or handle are skipped, and, if the title search is ticked, those that Crossref seems to know already. Start with a small number. Private or withdrawn items, and theses whose author field holds something other than names (such as a supervisor note), are not registered.",
      crUserBad: "The Crossref username is not entered correctly. A personal login is your email, a slash and the role, for example me@example.org/myrole.",
      st_doi_not_registered: "has a DOI with your prefix that is not registered",
      st_doi_conflict: "the DOI is registered for another page",
      st_not_sent: "not sent (stopped)",
      changed: "already in the collection, but the file has changed since: not uploaded again",
      pdfOnly: "PDF extension only",
      iPdfOnly: "Ticked: only files whose name ends in .pdf (in any case, such as .PDF) are counted and uploaded; other files in the folder are left alone. Untick it to upload every file.",
      testSession: "Test session: Crossref's live system is switched off, and usage data is marked as a test.",
      titleUpdate: (v: string) => `update ${v} available`,
      folderFixed: "(set when the app was started; it cannot be changed here)",
      startupError: "Command line:",
      stoppingDoi: "Stopping: nothing more is sent to Crossref. A batch already sent cannot be called back.",
    },
    fr: {
      lead: `Téléverse les PDF d’un dossier (ou, si « Extension PDF uniquement » est décoché, tous les fichiers) dans une collection DSpace. Chaque élément reçoit le nom du fichier comme titre et la date de modification du fichier comme description. Pour un PDF, l’année et la faculté saisies dans ses propriétés (Sujet et Mots-clés) sont aussi conservées. Si le formulaire de la collection exige une date et un type, ils sont fixés à 2211 et «${NB}Other${NB}» comme valeurs provisoires, à corriger plus tard.`,
      repository: "Dépôt", email: "Adresse e-mail", password: "Mot de passe",
      login: "Se connecter", connecting: "Connexion…", ub: "Université du Burundi", pickDefault: "Choisir un réglage par défaut…", demo: "Serveur de démonstration",
      // the item types in Check and Register, and the colon after a value (French: a narrow no-break space before it)
      kindNames: {"thesis": "thèse", "thesis?": "thèse ?", "article": "article", "other": "autre type", "unknown": "sans type"} as Record<string, string>,
      colon: " : ",
      demoHint: `Le serveur de démonstration (demo.dspace.org) est public et réinitialisé régulièrement${NB}: essayez-le uniquement avec des fichiers fictifs, jamais avec de vrais documents.`,
      loggedInAs: "Connecté en tant que", logout: "Se déconnecter", collection: "Collection",
      chooseFolder: "Choisir un dossier…", noFolder: "Aucun dossier choisi",
      inFolder: (n: number) => `${n} fichiers dans le dossier`, already: (n: number) => `${n} déjà téléversés`,
      toUpload: (n: number) => `${n} à téléverser`,
      start: "Démarrer le téléversement", stop: "Arrêter",
      pause: "Pause", resume: "Reprendre le téléversement",
      pausedNote: (when: string, n: number) => `Téléversement en pause (${when})${NB}: ${n} fichiers restants.`,
      interruptedNote: (when: string, n: number) => `Téléversement interrompu (${when}), l’application ayant été fermée${NB}: ${n} fichiers restants.`,
      nOfM: (i: number, n: number) => `${i} sur ${n}${NB}:`,
      uploadedN: (n: number) => `${n} téléversés`, failedN: (n: number) => `, ${n} en échec`,
      tooLarge: (size: string) => `trop volumineux pour le serveur web du dépôt (${size}). Son administrateur peut relever la limite (nginx${NB}: client_max_body_size).`,
      speedWindow: (rate: string) => `Débit${NB}: ${rate} (moyenne sur les 2 dernières minutes)`, speedStart: (rate: string) => `Débit${NB}: ${rate} (moyenne depuis le début)`,
      eta: (d: string, at: string) => `Encore environ ${d}${NB}: fin vers ${at}`, etaSoon: (at: string) => `Fin dans moins d’une minute, vers ${at}`, unitH: "h", unitMin: "min",
      bytesOf: (a: string, b: string) => `${a} sur ${b}`, noHandle: "(pas de handle)",
      noCollections: "Connecté, mais ce compte ne peut déposer dans aucune collection. Demandez à l’administrateur du dépôt les droits de dépôt (ou d’administrateur de collection).",
      checking: "Vérification de ce qui se trouve déjà dans la collection…", exists: "déjà dans la collection", awaiting: "en attente de validation",
      checkingRepo: "Vérification de tout le dépôt pour les fichiers déjà présents… (quelques minutes)", existsElsewhere: "déjà dans le dépôt (autre collection)",
      elsewhereAsk: (n: number, m: number, ex: string) => `${n} des ${m} fichiers à téléverser semblent déjà être dans le dépôt, dans d’autres collections (par exemple après leur description)${NB}: ${ex}. Les ignorer${NB}? Les téléverser de nouveau créerait des doublons.`,
      skipThem: "Les ignorer", uploadAnyway: "Les téléverser quand même",
      retrying: `Problème temporaire, nouvel essai${NB}:`, repaired: "fichier ajouté à l’élément existant",
      secondPass: "Nouvel essai des fichiers en échec dans une minute…",
      finished: "Terminé.", stopped: `En pause. «${NB}Reprendre${NB}» continue là où le téléversement s’est arrêté, même après la fermeture de l’application.`,
      stopping: "Mise en pause après le fichier en cours…",
      loginFailed: "Échec de la connexion : vérifiez l’adresse e-mail et le mot de passe.".replace(" :", NB + ":"),
      connectFailed: `Dépôt injoignable${NB}: vérifiez l’adresse et la connexion internet.`,
      details: "Détails",
      updateAvailable: (v: string) => `La version ${v} est disponible.`, updateNow: "Mettre à jour",
      updating: (pct: number) => `Téléchargement de la mise à jour… ${pct}${NB}%`, updateAfterRun: "Vous pourrez mettre à jour à la fin du téléversement, de la vérification ou de l’enregistrement.",
      updateFailed: `La mise à jour n’a pas pu être installée${NB}:`, version: "Version",
      checkUpdates: "Rechercher des mises à jour", checkingUpdates: "Recherche…", upToDate: "Vous avez la dernière version.",
      checkFailed: `Impossible de rechercher des mises à jour${NB}:`,
      telemetry: "Activer la télémétrie",
      telemetryHint: "Envoie des données d’utilisation aux développeurs de l’application (Open Development and Education) : connexions (serveur et e-mail, jamais le mot de passe), nom du dossier, noms de fichiers, titres, propriétés des PDF, envois réussis et échoués avec les messages d’erreur, vérifications et enregistrements de DOI avec leurs messages d’erreur et les réglages Crossref (jamais le mot de passe Crossref). Jamais les fichiers eux-mêmes.",
      consentTitle: "Aidez à améliorer DSpace Upload et permettez-nous de vous aider si besoin",
      consentLead: "L’application peut-elle envoyer des données d’utilisation ? Cela nous aide à vérifier que les envois fonctionnent et à corriger les problèmes plus vite.",
      consentYes: "Oui, envoyer les données d’utilisation", consentNo: "Non, merci",
      consentNote: "Vous pouvez modifier ce choix à tout moment avec la case en bas de la fenêtre.",
      remember: "Mémoriser le mot de passe sur cet ordinateur",
      tabLogin: "Connexion",
      loginFirst: "Connectez-vous d’abord.",
      tabUpload: "Envoi",
      tabDoi: "DOI Crossref",
      doiLead: "Trouver les éléments sans DOI (Vérifier : ne modifie rien). Puis enregistrer des DOI pour les thèses et mémoires dont les métadonnées sont complètes (Enregistrer). Essayez d’abord Enregistrer sur le système de test de Crossref.",
      crSettings: "Réglages Crossref",
      crTest: "Système de test (test.crossref.org) : rien n’est publié et DSpace n’est pas modifié",
      crLive: "Système réel : les DOI sont enregistrés et ajoutés aux éléments dans DSpace",
      crPrefix: "Préfixe DOI",
      crStem: "Début du suffixe DOI",
      crUser: "Nom d’utilisateur Crossref",
      crPassword: "Mot de passe Crossref",
      crDepositor: "Nom du déposant",
      crEmail: "E-mail du déposant",
      crInstitution: "Établissement (pour les thèses)",
      save: "Enregistrer les réglages",
      saved: "Enregistré.",
      scope: "Éléments de",
      wholeRepo: "tout le dépôt",
      kinds: "Quels éléments",
      kAll: "Tous",
      kArticles: "Articles seulement",
      kTheses: "Thèses et mémoires seulement",
      check: "Vérifier",
      register: "Enregistrer des DOI",
      atMost: "au plus",
      saveReport: "Enregistrer le rapport (CSV)",
      settingsMissing: "Remplissez et enregistrez d’abord les réglages Crossref.",
      depositing: "Envoi à Crossref…",
      waitingCr: "En attente du résultat de Crossref (cela peut prendre quelques minutes)…",
      st_has_doi: "a déjà un DOI",
      st_match: "trouvé dans Crossref",
      st_possible: "peut-être dans Crossref (à vérifier)",
      st_none: "absent de Crossref",
      st_ready: "prêt pour un DOI",
      st_not_ready: "manque",
      st_unsupported: "type pas encore pris en charge",
      st_lookup_failed: "échec de la recherche Crossref",
      st_registered: "DOI enregistré",
      st_test_ok: "accepté par le système de test",
      st_failed: "échec",
      st_pending: "Crossref n’a pas terminé",
      update: "Mettre à jour les notices Crossref", updLimit: "Notices à mettre à jour, au plus", updateOn: "Mettre à jour les notices sur",
      st_updated: "notice Crossref mise à jour", st_outdated: "notice Crossref à mettre à jour",
      iUpdate: "Pour les thèses qui ont déjà dans DSpace un DOI sous votre préfixe, l’application compare la notice de Crossref avec DSpace (auteurs, titre, année, page d’accueil, résumé). DSpace fait foi : sur le système réel, une notice qui diffère est renvoyée avec le même DOI, au plus ce nombre par passage. Aucun nouveau DOI n’est créé et DSpace n’est pas modifié. Sur le système de test, les différences sont seulement signalées. Vérifier les signale aussi.",
      confirmUpdate: (n: number) => `Envoyer jusqu’à ${n} notices corrigées au système réel de Crossref ? Chacune remplace la notice de Crossref par les métadonnées de DSpace. Aucun nouveau DOI n’est créé.`,
      searchTitles: "Chercher d’abord le même titre dans Crossref", st_not_searched: "pas de DOI dans DSpace (Crossref non consulté)",
      iSearchTitles: "Pour les éléments sans DOI, l’application cherche dans Crossref par titre et premier auteur. Enregistrer ignore alors toute thèse dont un titre semblable s’y trouve, même si ce n’est que peut-être la même œuvre. Laissez cette case décochée si les doublons et les DOI attribués ailleurs sont traités avant l’arrivée des éléments dans DSpace. L’application vérifie toujours si un DOI déjà dans DSpace, ou celui que l’élément recevrait, est enregistré. Décochée à chaque démarrage.",
      confirmNoSearch: "Les mêmes titres ne seront pas d’abord recherchés dans Crossref.",
      regLimit: "Thèses à enregistrer, au plus",
      checkNote: "Vérifier : rien n’est modifié, ni dans Crossref ni dans DSpace.",
      registerOn: "Enregistrer sur",
      st_uncatalogued: "envoyé, pas encore catalogué (pas d’auteur ; le titre est le nom du fichier)",
      st_unknown_type: "pas de dc.type, et ne ressemble pas à une thèse",
      crExample: (d: string) => `Les DOI seront de la forme ${d}`,
      itemNofM: (i: number, n: number) => `Élément ${i} sur ${n}`,
      confirmLive: (n: number) => `Enregistrer jusqu’à ${n} DOI sur le système réel de Crossref et les ajouter aux éléments dans DSpace ? Les DOI sont permanents.`,
      moreInfo: "Plus d’informations",
      iRepository: "L’adresse du dépôt DSpace, telle que vous l’ouvrez dans un navigateur, par exemple https://repository.ub.edu.bi. L’application ajoute elle-même /server/api.",
      iRemember: "Les mots de passe DSpace et Crossref sont enregistrés dans le fichier de réglages de l’application sur cet ordinateur, lisible seulement par votre compte. Ne cochez pas cette case sur un ordinateur partagé : le mot de passe Crossref n’est alors gardé que jusqu’à la fermeture de l’application.",
      iCollection: "Seules les collections dans lesquelles ce compte peut déposer sont proposées. S’il en manque une, demandez les droits de dépôt à l’administrateur du dépôt.",
      iFolder: "Tous les fichiers du dossier et de ses sous-dossiers sont envoyés ; les fichiers cachés et système (Thumbs.db, desktop.ini, fichiers ~$) sont ignorés. La description de chaque item indique de quel fichier il vient, et l’application tient la liste de ce qu’elle a envoyé (.dspace-upload-ledger.jsonl, dans le dossier, qui doit être modifiable) : aucun fichier n’est envoyé deux fois, vous pouvez arrêter et reprendre à tout moment. Un fichier modifié depuis son envoi est signalé, pas renvoyé.",
      iCrSystem: "Commencez par le système de test : il vérifie les notices comme le système réel, mais ne publie rien et ne modifie pas DSpace. Passez au système réel seulement après un essai réussi.",
      iCrPrefix: "Le préfixe DOI de votre organisation, attribué par Crossref avec l’adhésion. Il commence par 10. (par exemple 10.12345).",
      iCrStem: "Le début de chaque DOI après le préfixe, pour distinguer ces DOI des autres sous le même préfixe. Le numéro du handle de l’item est ajouté : préfixe/début.numéro. Un DOI enregistré sur le système réel ne peut plus être modifié.",
      iCrUser: "L’identifiant du système de dépôt de Crossref. Pour un compte de rôle, le nom du rôle. Pour un compte personnel, votre e-mail, une barre oblique et le rôle : moi@exemple.org/monrole.",
      iCrDepositor: "Qui envoie les notices (une personne ou la bibliothèque), tel que Crossref l’indique dans ses rapports.",
      iCrEmail: "Crossref envoie le résultat de chaque lot à cette adresse, y compris les erreurs.",
      iCrInstitution: "L’établissement qui délivre le diplôme, inscrit dans chaque notice de thèse. La faculté ou l’institut indiqué dans dc.publisher est ajouté comme département.",
      iScope: "Tout le dépôt, ou l’une des collections dans lesquelles ce compte peut déposer.",
      iKinds: "Le genre vient du dc.type de l’item ; sans lui, « thesis? » est une supposition d’après le titre. Tous les genres peuvent être recherchés dans Crossref ; pour l’instant, seules les thèses dont le dc.type l’indique peuvent être enregistrées.",
      iCheck: "Vérifier liste les items avec et sans DOI et ce qui manque aux thèses. Si la recherche par titre est cochée, il recherche aussi dans Crossref chaque item sans DOI, par titre, auteurs et année. Il produit un rapport à enregistrer en CSV. « Trouvé dans Crossref » signifie une correspondance proche : l’œuvre a probablement déjà un DOI de son éditeur.",
      iRegLimit: "Enregistrer envoie au plus ce nombre de thèses par passage, par lots de 20, et attend la réponse de Crossref pour chaque lot (en général quelques minutes). Les thèses sans auteur, année ou handle sont ignorées, ainsi que, si la recherche par titre est cochée, celles que Crossref semble déjà connaître. Commencez par un petit nombre. Les items privés ou retirés, et les thèses dont le champ auteur contient autre chose que des noms (par exemple une mention du directeur), ne sont pas enregistrés.",
      crUserBad: "Le nom d’utilisateur Crossref n’est pas saisi correctement. Un identifiant personnel s’écrit e-mail, barre oblique et rôle, par exemple moi@exemple.org/monrole.",
      st_doi_not_registered: "a un DOI de votre préfixe qui n’est pas enregistré",
      st_doi_conflict: "le DOI est enregistré pour une autre page",
      st_not_sent: "non envoyé (arrêté)",
      changed: "déjà dans la collection, mais le fichier a changé depuis : pas renvoyé",
      pdfOnly: "Extension PDF uniquement",
      iPdfOnly: "Coché : seuls les fichiers dont le nom se termine par .pdf (majuscules ou minuscules, par exemple .PDF) sont comptés et envoyés ; les autres fichiers du dossier sont laissés de côté. Décochez pour envoyer tous les fichiers.",
      testSession: "Session de test : le système réel de Crossref est désactivé, et les données d’utilisation sont marquées comme test.",
      titleUpdate: (v: string) => `mise à jour ${v} disponible`,
      folderFixed: "(fixé au lancement de l’application ; il ne peut pas être changé ici)",
      startupError: "Ligne de commande :",
      stoppingDoi: "Arrêt : plus rien n’est envoyé à Crossref. Un lot déjà envoyé ne peut pas être rappelé.",
    },
    es: {
      lead: "Sube los PDF de una carpeta (o, si «Solo la extensión PDF» está desmarcado, todos los archivos) a una colección de DSpace. Cada ítem recibe el nombre del archivo como título y la fecha de modificación del archivo como descripción. En un PDF, también se conservan el año y la facultad escritos en sus propiedades (Asunto y Palabras clave). Si el formulario de la colección exige una fecha y un tipo, se rellenan provisionalmente con 2211 y «Other», para corregirlos más adelante.",
      repository: "Repositorio", email: "Correo electrónico", password: "Contraseña",
      login: "Iniciar sesión", connecting: "Conectando…", ub: "Université du Burundi", pickDefault: "Elegir un valor predeterminado…", demo: "Servidor de demostración",
      // the item types in Check and Register, and the colon after a value (French: a narrow no-break space before it)
      kindNames: {"thesis": "tesis", "thesis?": "¿tesis?", "article": "artículo", "other": "otro tipo", "unknown": "sin tipo"} as Record<string, string>,
      colon: ": ",
      demoHint: "El servidor de demostración (demo.dspace.org) es público y se reinicia con regularidad: pruébelo solo con archivos de prueba, nunca con documentos reales.",
      loggedInAs: "Sesión iniciada como", logout: "Cerrar sesión", collection: "Colección",
      chooseFolder: "Elegir carpeta…", noFolder: "Ninguna carpeta elegida",
      inFolder: (n: number) => `${n} archivos en la carpeta`, already: (n: number) => `${n} ya subidos`,
      toUpload: (n: number) => `${n} por subir`,
      start: "Iniciar la subida", stop: "Detener",
      pause: "Pausa", resume: "Reanudar la subida",
      pausedNote: (when: string, n: number) => `Subida en pausa (${when}): quedan ${n} archivos.`,
      interruptedNote: (when: string, n: number) => `Subida interrumpida (${when}) al cerrarse la aplicación: quedan ${n} archivos.`,
      nOfM: (i: number, n: number) => `${i} de ${n}:`,
      uploadedN: (n: number) => `${n} subidos`, failedN: (n: number) => `, ${n} con error`,
      tooLarge: (size: string) => `demasiado grande para el servidor web del repositorio (${size}). Su administrador puede aumentar el límite (nginx: client_max_body_size).`,
      speedWindow: (rate: string) => `Velocidad: ${rate} (media de los últimos 2 minutos)`, speedStart: (rate: string) => `Velocidad: ${rate} (media desde el inicio)`,
      eta: (d: string, at: string) => `Quedan unos ${d}: fin hacia las ${at}`, etaSoon: (at: string) => `Termina en menos de un minuto, hacia las ${at}`, unitH: "h", unitMin: "min",
      bytesOf: (a: string, b: string) => `${a} de ${b}`, noHandle: "(sin handle)",
      noCollections: "Sesión iniciada, pero esta cuenta no puede depositar en ninguna colección. Pida al administrador del repositorio permisos de depósito (o de administrador de colección).",
      checking: "Comprobando lo que ya está en la colección…", exists: "ya está en la colección", awaiting: "pendiente de revisión",
      checkingRepo: "Comprobando todo el repositorio en busca de archivos ya presentes… (unos minutos)", existsElsewhere: "ya en el repositorio (otra colección)",
      elsewhereAsk: (n: number, m: number, ex: string) => `${n} de los ${m} archivos que subir parecen estar ya en el repositorio, en otras colecciones (por ejemplo, tras su descripción): ${ex}. ¿Omitirlos? Subirlos de nuevo crearía duplicados.`,
      skipThem: "Omitirlos", uploadAnyway: "Subirlos igualmente",
      retrying: "Problema temporal, reintentando:", repaired: "archivo añadido al ítem existente",
      secondPass: "Se volverán a intentar los archivos con error dentro de un minuto…",
      finished: "Terminado.", stopped: "En pausa. «Reanudar la subida» continúa donde se quedó, también después de cerrar la aplicación.",
      stopping: "Pausando después del archivo actual…",
      loginFailed: "Error al iniciar sesión: compruebe el correo electrónico y la contraseña.",
      connectFailed: "No se pudo acceder al repositorio: compruebe la dirección y la conexión a internet.",
      details: "Detalles",
      updateAvailable: (v: string) => `La versión ${v} está disponible.`, updateNow: "Actualizar ahora",
      updating: (pct: number) => `Descargando la actualización… ${pct} %`, updateAfterRun: "Podrá actualizar cuando termine la subida, la comprobación o el registro.",
      updateFailed: "No se pudo instalar la actualización:", version: "Versión",
      checkUpdates: "Buscar actualizaciones", checkingUpdates: "Buscando…", upToDate: "Tiene la versión más reciente.",
      checkFailed: "No se pudieron buscar actualizaciones:",
      telemetry: "Activar la telemetría",
      telemetryHint: "Envía datos de uso a los desarrolladores de la aplicación (Open Development and Education): inicios de sesión (servidor y correo, nunca la contraseña), el nombre de la carpeta, nombres de archivo, títulos, propiedades de los PDF, subidas correctas y fallidas con los mensajes de error, y comprobaciones y registros de DOI con sus mensajes de error y la configuración de Crossref (nunca la contraseña de Crossref). Nunca los archivos.",
      consentTitle: "Ayude a mejorar DSpace Upload y permítanos ayudarle si lo necesita",
      consentLead: "¿Puede la aplicación enviar datos de uso? Así podemos comprobar que las subidas funcionan y corregir los problemas antes.",
      consentYes: "Sí, enviar datos de uso", consentNo: "No, gracias",
      consentNote: "Puede cambiarlo en cualquier momento con la casilla de la parte inferior de la ventana.",
      remember: "Recordar la contraseña en este ordenador",
      tabLogin: "Inicio de sesión",
      loginFirst: "Inicie sesión primero.",
      tabUpload: "Subida",
      tabDoi: "DOI de Crossref",
      doiLead: "Encontrar los ítems sin DOI (Comprobar: no cambia nada). Después, registrar DOI para las tesis con metadatos completos (Registrar). Pruebe Registrar primero en el sistema de prueba de Crossref.",
      crSettings: "Configuración de Crossref",
      crTest: "Sistema de prueba (test.crossref.org): no se publica nada y DSpace no cambia",
      crLive: "Sistema real: los DOI se registran y se añaden a los ítems en DSpace",
      crPrefix: "Prefijo DOI",
      crStem: "Inicio del sufijo DOI",
      crUser: "Usuario de Crossref",
      crPassword: "Contraseña de Crossref",
      crDepositor: "Nombre del depositante",
      crEmail: "Correo del depositante",
      crInstitution: "Institución (para tesis)",
      save: "Guardar",
      saved: "Guardado.",
      scope: "Ítems de",
      wholeRepo: "todo el repositorio",
      kinds: "Qué ítems",
      kAll: "Todos",
      kArticles: "Solo artículos",
      kTheses: "Solo tesis",
      check: "Comprobar",
      register: "Registrar DOI",
      atMost: "como máximo",
      saveReport: "Guardar informe (CSV)",
      settingsMissing: "Rellene y guarde primero la configuración de Crossref.",
      depositing: "Enviando a Crossref…",
      waitingCr: "Esperando el resultado de Crossref (puede tardar unos minutos)…",
      st_has_doi: "ya tiene DOI",
      st_match: "encontrado en Crossref",
      st_possible: "quizá en Crossref (revisar a mano)",
      st_none: "no está en Crossref",
      st_ready: "listo para un DOI",
      st_not_ready: "falta",
      st_unsupported: "tipo aún no admitido",
      st_lookup_failed: "falló la búsqueda en Crossref",
      st_registered: "DOI registrado",
      st_test_ok: "aceptado por el sistema de prueba",
      st_failed: "falló",
      st_pending: "Crossref no ha terminado",
      update: "Actualizar los registros de Crossref", updLimit: "Registros que actualizar, como máximo", updateOn: "Actualizar registros en",
      st_updated: "registro de Crossref actualizado", st_outdated: "registro de Crossref desactualizado",
      iUpdate: "Para las tesis que ya tienen en DSpace un DOI con su prefijo, la aplicación compara el registro de Crossref con DSpace (autores, título, año, página de destino, resumen). DSpace es la referencia: en el sistema real, un registro que difiere se vuelve a enviar con el mismo DOI, como máximo este número por ejecución. No se crean DOI nuevos ni se cambia DSpace. En el sistema de prueba las diferencias solo se enumeran. Comprobar también las señala.",
      confirmUpdate: (n: number) => `¿Enviar hasta ${n} registros corregidos al sistema real de Crossref? Cada uno sustituye el registro de Crossref por los metadatos de DSpace. No se crean DOI nuevos.`,
      searchTitles: "Buscar antes el mismo título en Crossref", st_not_searched: "sin DOI en DSpace (no se buscó en Crossref)",
      iSearchTitles: "Para los ítems sin DOI, la aplicación busca en Crossref por título y primer autor. Registrar omite entonces toda tesis con un título parecido allí, aunque solo sea quizá la misma obra. Déjela sin marcar si los duplicados y los DOI de otras fuentes se resuelven antes de que los ítems lleguen a DSpace. Siempre se comprueba si está registrado un DOI que ya está en DSpace o el que recibiría el ítem. Sin marcar en cada inicio.",
      confirmNoSearch: "No se buscarán antes los mismos títulos en Crossref.",
      regLimit: "Tesis que registrar, como máximo",
      checkNote: "Comprobar: no se cambia nada, ni en Crossref ni en DSpace.",
      registerOn: "Registrar en",
      st_uncatalogued: "subido, aún sin catalogar (sin autor; el título es el nombre del archivo)",
      st_unknown_type: "sin dc.type, y no parece una tesis",
      crExample: (d: string) => `Los DOI tendrán la forma ${d}`,
      itemNofM: (i: number, n: number) => `Ítem ${i} de ${n}`,
      confirmLive: (n: number) => `¿Registrar hasta ${n} DOI en el sistema real de Crossref y añadirlos a los ítems en DSpace? Los DOI son permanentes.`,
      moreInfo: "Más información",
      iRepository: "La dirección del repositorio DSpace, tal como la abre en un navegador, por ejemplo https://repository.ub.edu.bi. La aplicación añade /server/api por sí misma.",
      iRemember: "Las contraseñas de DSpace y Crossref se guardan en el archivo de configuración de la aplicación en este ordenador, legible solo por su cuenta de usuario. No marque la casilla en un ordenador compartido: la contraseña de Crossref se guarda entonces solo hasta que se cierre la aplicación.",
      iCollection: "Solo aparecen las colecciones en las que esta cuenta puede depositar. Si falta alguna, pida permisos de depósito al administrador del repositorio.",
      iFolder: "Se suben todos los archivos de la carpeta y sus subcarpetas; los archivos ocultos y de sistema (Thumbs.db, desktop.ini, archivos ~$) se omiten. La descripción de cada ítem indica de qué archivo procede, y la aplicación lleva una lista de lo que ha subido (.dspace-upload-ledger.jsonl, en la carpeta, que debe poder escribirse), así que ningún archivo se sube dos veces: puede parar y volver a empezar cuando quiera. Un archivo modificado después de subirlo se señala, no se vuelve a subir.",
      iCrSystem: "Use primero el sistema de prueba: comprueba los registros igual que el sistema real, pero no publica nada ni cambia DSpace. Pase al sistema real solo después de una prueba correcta.",
      iCrPrefix: "El prefijo DOI de su organización, que Crossref asigna con la membresía. Empieza por 10. (por ejemplo 10.12345).",
      iCrStem: "El inicio de cada DOI tras el prefijo, para distinguir estos DOI de otros con el mismo prefijo. Se añade el número del handle del ítem: prefijo/inicio.número. Un DOI registrado en el sistema real no se puede cambiar.",
      iCrUser: "El usuario del sistema de depósito de Crossref. Para una cuenta de rol, el nombre del rol. Para una cuenta personal, su correo, una barra y el rol: yo@ejemplo.org/mirol.",
      iCrDepositor: "Quién envía los registros (una persona o la biblioteca), tal como Crossref lo muestra en sus informes.",
      iCrEmail: "Crossref envía el resultado de cada lote a esta dirección, incluidos los errores.",
      iCrInstitution: "La institución que otorga el título, que figura en cada registro de tesis. La facultad o el instituto de dc.publisher se añade como departamento.",
      iScope: "Todo el repositorio, o una de las colecciones en las que esta cuenta puede depositar.",
      iKinds: "El tipo viene del dc.type del ítem; sin él, «thesis?» es una suposición a partir del título. Todos los tipos se pueden buscar en Crossref; por ahora solo se pueden registrar tesis cuyo dc.type lo indique.",
      iCheck: "Comprobar enumera los ítems con y sin DOI y lo que falta a las tesis. Si la búsqueda por título está marcada, también busca en Crossref cada ítem sin DOI, por título, autores y año. Crea un informe que puede guardar en CSV. «Encontrado en Crossref» indica una coincidencia cercana: probablemente la obra ya tiene un DOI de su editorial.",
      iRegLimit: "Registrar envía como máximo este número de tesis por ejecución, en lotes de 20, y espera la respuesta de Crossref a cada lote (normalmente unos minutos). Se omiten las tesis que no tienen autor, año o handle y, si la búsqueda por título está marcada, las que Crossref parece conocer ya. Empiece con un número pequeño. No se registran los ítems privados o retirados, ni las tesis cuyo campo de autor contiene algo que no son nombres (como una nota del director).",
      crUserBad: "El usuario de Crossref no está bien escrito. Un usuario personal es su correo, una barra y el rol, por ejemplo yo@ejemplo.org/mirol.",
      st_doi_not_registered: "tiene un DOI de su prefijo que no está registrado",
      st_doi_conflict: "el DOI está registrado para otra página",
      st_not_sent: "no enviado (detenido)",
      changed: "ya está en la colección, pero el archivo ha cambiado desde entonces: no se vuelve a subir",
      pdfOnly: "Solo la extensión PDF",
      iPdfOnly: "Marcado: solo se cuentan y suben los archivos cuyo nombre termina en .pdf (en mayúsculas o minúsculas, como .PDF); los demás archivos de la carpeta se dejan. Desmárquelo para subir todos los archivos.",
      testSession: "Sesión de prueba: el sistema real de Crossref está desactivado y los datos de uso se marcan como prueba.",
      titleUpdate: (v: string) => `actualización ${v} disponible`,
      folderFixed: "(fijada al iniciar la aplicación; no se puede cambiar aquí)",
      startupError: "Línea de comandos:",
      stoppingDoi: "Deteniendo: no se envía nada más a Crossref. Un lote ya enviado no se puede retirar.",
    },
    pt: {
      lead: "Envia os PDF de uma pasta (ou, com «Apenas a extensão PDF» desmarcado, todos os ficheiros) para uma coleção DSpace. Cada item recebe o nome do ficheiro como título e a data de modificação do ficheiro como descrição. Num PDF, o ano e a faculdade escritos nas suas propriedades (Assunto e Palavras-chave) também são mantidos. Se o formulário da coleção exigir uma data e um tipo, são preenchidos provisoriamente com 2211 e «Other», a corrigir mais tarde.",
      repository: "Repositório", email: "E-mail", password: "Palavra-passe",
      login: "Iniciar sessão", connecting: "A ligar…", ub: "Université du Burundi", pickDefault: "Escolher uma predefinição…", demo: "Servidor de demonstração",
      // the item types in Check and Register, and the colon after a value (French: a narrow no-break space before it)
      kindNames: {"thesis": "tese", "thesis?": "tese?", "article": "artigo", "other": "outro tipo", "unknown": "sem tipo"} as Record<string, string>,
      colon: ": ",
      demoHint: "O servidor de demonstração (demo.dspace.org) é público e reposto regularmente: experimente-o apenas com ficheiros fictícios, nunca com documentos reais.",
      loggedInAs: "Sessão iniciada como", logout: "Terminar sessão", collection: "Coleção",
      chooseFolder: "Escolher pasta…", noFolder: "Nenhuma pasta escolhida",
      inFolder: (n: number) => `${n} ficheiros na pasta`, already: (n: number) => `${n} já enviados`,
      toUpload: (n: number) => `${n} por enviar`,
      start: "Iniciar o envio", stop: "Parar",
      pause: "Pausa", resume: "Retomar o envio",
      pausedNote: (when: string, n: number) => `Envio em pausa (${when}): faltam ${n} ficheiros.`,
      interruptedNote: (when: string, n: number) => `Envio interrompido (${when}) ao fechar a aplicação: faltam ${n} ficheiros.`,
      nOfM: (i: number, n: number) => `${i} de ${n}:`,
      uploadedN: (n: number) => `${n} enviados`, failedN: (n: number) => `, ${n} com erro`,
      tooLarge: (size: string) => `demasiado grande para o servidor web do repositório (${size}). O administrador pode aumentar o limite (nginx: client_max_body_size).`,
      speedWindow: (rate: string) => `Velocidade: ${rate} (média dos últimos 2 minutos)`, speedStart: (rate: string) => `Velocidade: ${rate} (média desde o início)`,
      eta: (d: string, at: string) => `Faltam cerca de ${d}: fim por volta das ${at}`, etaSoon: (at: string) => `Termina em menos de um minuto, por volta das ${at}`, unitH: "h", unitMin: "min",
      bytesOf: (a: string, b: string) => `${a} de ${b}`, noHandle: "(sem handle)",
      noCollections: "Sessão iniciada, mas esta conta não pode depositar em nenhuma coleção. Peça ao administrador do repositório permissões de depósito (ou de administrador de coleção).",
      checking: "A verificar o que já está na coleção…", exists: "já está na coleção", awaiting: "a aguardar revisão",
      checkingRepo: "A verificar todo o repositório à procura de ficheiros já presentes… (alguns minutos)", existsElsewhere: "já no repositório (outra coleção)",
      elsewhereAsk: (n: number, m: number, ex: string) => `${n} dos ${m} ficheiros a enviar parecem já estar no repositório, noutras coleções (por exemplo, depois de descritos): ${ex}. Ignorá-los? Enviá-los de novo criaria duplicados.`,
      skipThem: "Ignorá-los", uploadAnyway: "Enviá-los mesmo assim",
      retrying: "Problema temporário, nova tentativa:", repaired: "ficheiro adicionado ao item existente",
      secondPass: "Nova tentativa dos ficheiros com erro dentro de um minuto…",
      finished: "Concluído.", stopped: "Em pausa. «Retomar o envio» continua onde parou, mesmo depois de fechar a aplicação.",
      stopping: "A pausar depois do ficheiro atual…",
      loginFailed: "Falha ao iniciar sessão: verifique o e-mail e a palavra-passe.",
      connectFailed: "Não foi possível aceder ao repositório: verifique o endereço e a ligação à internet.",
      details: "Detalhes",
      updateAvailable: (v: string) => `A versão ${v} está disponível.`, updateNow: "Atualizar agora",
      updating: (pct: number) => `A transferir a atualização… ${pct} %`, updateAfterRun: "Poderá atualizar quando o envio, a verificação ou o registo terminar.",
      updateFailed: "Não foi possível instalar a atualização:", version: "Versão",
      checkUpdates: "Procurar atualizações", checkingUpdates: "A procurar…", upToDate: "Tem a versão mais recente.",
      checkFailed: "Não foi possível procurar atualizações:",
      telemetry: "Ativar a telemetria",
      telemetryHint: "Envia dados de utilização aos programadores da aplicação (Open Development and Education): inícios de sessão (servidor e e-mail, nunca a palavra-passe), o nome da pasta, nomes de ficheiros, títulos, propriedades dos PDF, envios bem-sucedidos e falhados com as mensagens de erro, e verificações e registos de DOI com as mensagens de erro e as definições do Crossref (nunca a palavra-passe do Crossref). Nunca os próprios ficheiros.",
      consentTitle: "Ajude a melhorar o DSpace Upload e permita-nos apoiá-lo, se necessário",
      consentLead: "A aplicação pode enviar dados de utilização? Isso ajuda-nos a verificar se os envios funcionam e a corrigir problemas mais cedo.",
      consentYes: "Sim, enviar dados de utilização", consentNo: "Não, obrigado",
      consentNote: "Pode alterar esta opção a qualquer momento na caixa no fundo da janela.",
      remember: "Memorizar a palavra-passe neste computador",
      tabLogin: "Sessão",
      loginFirst: "Inicie sessão primeiro.",
      tabUpload: "Envio",
      tabDoi: "DOI Crossref",
      doiLead: "Encontrar os itens sem DOI (Verificar: não altera nada). Depois, registar DOI para as teses com metadados completos (Registar). Experimente Registar primeiro no sistema de teste do Crossref.",
      crSettings: "Definições do Crossref",
      crTest: "Sistema de teste (test.crossref.org): nada é publicado e o DSpace não é alterado",
      crLive: "Sistema real: os DOI são registados e acrescentados aos itens no DSpace",
      crPrefix: "Prefixo DOI",
      crStem: "Início do sufixo DOI",
      crUser: "Utilizador do Crossref",
      crPassword: "Palavra-passe do Crossref",
      crDepositor: "Nome do depositante",
      crEmail: "E-mail do depositante",
      crInstitution: "Instituição (para teses)",
      save: "Guardar",
      saved: "Guardado.",
      scope: "Itens de",
      wholeRepo: "todo o repositório",
      kinds: "Que itens",
      kAll: "Todos",
      kArticles: "Só artigos",
      kTheses: "Só teses",
      check: "Verificar",
      register: "Registar DOI",
      atMost: "no máximo",
      saveReport: "Guardar relatório (CSV)",
      settingsMissing: "Preencha e guarde primeiro as definições do Crossref.",
      depositing: "A enviar para o Crossref…",
      waitingCr: "À espera do resultado do Crossref (pode demorar alguns minutos)…",
      st_has_doi: "já tem DOI",
      st_match: "encontrado no Crossref",
      st_possible: "talvez no Crossref (verificar à mão)",
      st_none: "não está no Crossref",
      st_ready: "pronto para um DOI",
      st_not_ready: "falta",
      st_unsupported: "tipo ainda não suportado",
      st_lookup_failed: "falhou a pesquisa no Crossref",
      st_registered: "DOI registado",
      st_test_ok: "aceite pelo sistema de teste",
      st_failed: "falhou",
      st_pending: "o Crossref não terminou",
      update: "Atualizar os registos do Crossref", updLimit: "Registos a atualizar, no máximo", updateOn: "Atualizar registos em",
      st_updated: "registo Crossref atualizado", st_outdated: "registo Crossref desatualizado",
      iUpdate: "Para as teses que já têm no DSpace um DOI com o seu prefixo, a aplicação compara o registo do Crossref com o DSpace (autores, título, ano, página de destino, resumo). O DSpace é a referência: no sistema real, um registo diferente volta a ser enviado com o mesmo DOI, no máximo este número por execução. Não são criados novos DOI nem o DSpace é alterado. No sistema de teste, as diferenças são apenas listadas. Verificar também as assinala.",
      confirmUpdate: (n: number) => `Enviar até ${n} registos corrigidos para o sistema real do Crossref? Cada um substitui o registo do Crossref pelos metadados do DSpace. Não são criados novos DOI.`,
      searchTitles: "Procurar primeiro o mesmo título no Crossref", st_not_searched: "sem DOI no DSpace (Crossref não consultado)",
      iSearchTitles: "Para os itens sem DOI, a aplicação procura no Crossref por título e primeiro autor. Registar ignora então todas as teses com um título semelhante lá, mesmo que seja apenas talvez a mesma obra. Deixe desmarcada se os duplicados e os DOI atribuídos noutro lado forem tratados antes de os itens chegarem ao DSpace. Verifica-se sempre se um DOI já no DSpace, ou o que o item receberia, está registado. Desmarcada em cada arranque.",
      confirmNoSearch: "Os mesmos títulos não serão procurados primeiro no Crossref.",
      regLimit: "Teses a registar, no máximo",
      checkNote: "Verificar: nada é alterado, nem no Crossref nem no DSpace.",
      registerOn: "Registar em",
      st_uncatalogued: "enviado, ainda não catalogado (sem autor; o título é o nome do ficheiro)",
      st_unknown_type: "sem dc.type, e não parece uma tese",
      crExample: (d: string) => `Os DOI terão a forma ${d}`,
      itemNofM: (i: number, n: number) => `Item ${i} de ${n}`,
      confirmLive: (n: number) => `Registar até ${n} DOI no sistema real do Crossref e acrescentá-los aos itens no DSpace? Os DOI são permanentes.`,
      moreInfo: "Mais informações",
      iRepository: "O endereço do repositório DSpace, tal como o abre num navegador, por exemplo https://repository.ub.edu.bi. A aplicação acrescenta /server/api automaticamente.",
      iRemember: "As palavras-passe do DSpace e do Crossref ficam guardadas no ficheiro de definições da aplicação neste computador, legível apenas pela sua conta de utilizador. Não marque esta opção num computador partilhado: a palavra-passe do Crossref fica então guardada só até a aplicação fechar.",
      iCollection: "Só aparecem as coleções em que esta conta pode depositar. Se faltar alguma, peça permissões de depósito ao administrador do repositório.",
      iFolder: "São enviados todos os ficheiros da pasta e das subpastas; os ficheiros ocultos e de sistema (Thumbs.db, desktop.ini, ficheiros ~$) são ignorados. A descrição de cada item indica de que ficheiro veio, e a aplicação mantém uma lista do que enviou (.dspace-upload-ledger.jsonl, na pasta, que tem de poder ser escrita), por isso nenhum ficheiro é enviado duas vezes: pode parar e recomeçar quando quiser. Um ficheiro alterado depois de enviado é assinalado, não é enviado de novo.",
      iCrSystem: "Use primeiro o sistema de teste: verifica os registos como o sistema real, mas não publica nada nem altera o DSpace. Passe ao sistema real só depois de um teste bem-sucedido.",
      iCrPrefix: "O prefixo DOI da sua organização, atribuído pelo Crossref com a adesão. Começa por 10. (por exemplo 10.12345).",
      iCrStem: "O início de cada DOI depois do prefixo, para distinguir estes DOI de outros com o mesmo prefixo. É acrescentado o número do handle do item: prefixo/início.número. Um DOI registado no sistema real não pode ser alterado.",
      iCrUser: "O utilizador do sistema de depósito do Crossref. Para uma conta de função, o nome da função. Para uma conta pessoal, o seu e-mail, uma barra e a função: eu@exemplo.org/minhafuncao.",
      iCrDepositor: "Quem envia os registos (uma pessoa ou a biblioteca), tal como o Crossref o mostra nos seus relatórios.",
      iCrEmail: "O Crossref envia o resultado de cada lote para este endereço, incluindo os erros.",
      iCrInstitution: "A instituição que confere o grau, escrita em cada registo de tese. A faculdade ou o instituto em dc.publisher é acrescentado como departamento.",
      iScope: "Todo o repositório, ou uma das coleções em que esta conta pode depositar.",
      iKinds: "O tipo vem do dc.type do item; sem ele, «thesis?» é uma suposição a partir do título. Todos os tipos podem ser procurados no Crossref; por agora só as teses cujo dc.type o indique podem ser registadas.",
      iCheck: "Verificar lista os itens com e sem DOI e o que falta às teses. Se a pesquisa por título estiver marcada, também procura no Crossref cada item sem DOI, por título, autores e ano. Cria um relatório que pode guardar em CSV. «Encontrado no Crossref» indica uma correspondência próxima: a obra provavelmente já tem um DOI da sua editora.",
      iRegLimit: "Registar envia no máximo este número de teses por execução, em lotes de 20, e espera pela resposta do Crossref a cada lote (normalmente alguns minutos). São ignoradas as teses sem autor, ano ou handle e, se a pesquisa por título estiver marcada, as que o Crossref parece já conhecer. Comece com um número pequeno. Não são registados os itens privados ou retirados, nem as teses cujo campo de autor contém algo que não sejam nomes (como uma nota do orientador).",
      crUserBad: "O utilizador do Crossref não está escrito corretamente. Um utilizador pessoal é o seu e-mail, uma barra e a função, por exemplo eu@exemplo.org/minhafuncao.",
      st_doi_not_registered: "tem um DOI do seu prefixo que não está registado",
      st_doi_conflict: "o DOI está registado para outra página",
      st_not_sent: "não enviado (parado)",
      changed: "já está na coleção, mas o ficheiro mudou desde então: não é enviado de novo",
      pdfOnly: "Apenas a extensão PDF",
      iPdfOnly: "Marcado: só são contados e enviados os ficheiros cujo nome termina em .pdf (em maiúsculas ou minúsculas, como .PDF); os outros ficheiros da pasta ficam de fora. Desmarque para enviar todos os ficheiros.",
      testSession: "Sessão de teste: o sistema real do Crossref está desligado e os dados de utilização são marcados como teste.",
      titleUpdate: (v: string) => `atualização ${v} disponível`,
      folderFixed: "(definida ao iniciar a aplicação; não pode ser alterada aqui)",
      startupError: "Linha de comandos:",
      stoppingDoi: "A parar: nada mais é enviado ao Crossref. Um lote já enviado não pode ser retirado.",
    },
    sw: {
      lead: "Hupakia PDF zilizo kwenye folda (au, \"Kiendelezi cha PDF pekee\" kisipochaguliwa, kila faili) kwenye mkusanyiko wa DSpace. Kila kipengele hupewa jina la faili kama kichwa na tarehe ya mwisho faili lilipobadilishwa kama maelezo. Kwa PDF, mwaka na kitivo vilivyoandikwa kwenye sifa zake (Subject na Keywords) huhifadhiwa pia. Ikiwa fomu ya mkusanyiko inahitaji tarehe na aina, zinajazwa kwa muda kama 2211 na \"Other\", ili zirekebishwe baadaye.",
      repository: "Hazina", email: "Barua pepe", password: "Nenosiri",
      login: "Ingia", connecting: "Inaunganisha…", ub: "Université du Burundi", pickDefault: "Chagua chaguo-msingi…", demo: "Seva ya majaribio",
      // the item types in Check and Register, and the colon after a value (French: a narrow no-break space before it)
      kindNames: {"thesis": "tasnifu", "thesis?": "tasnifu?", "article": "makala", "other": "aina nyingine", "unknown": "hakuna aina"} as Record<string, string>,
      colon: ": ",
      demoHint: "Seva ya majaribio (demo.dspace.org) ni ya umma na huwekwa upya mara kwa mara: ijaribu kwa faili za majaribio tu, kamwe si nyaraka halisi.",
      loggedInAs: "Umeingia kama", logout: "Toka", collection: "Mkusanyiko",
      chooseFolder: "Chagua folda…", noFolder: "Hakuna folda iliyochaguliwa",
      inFolder: (n: number) => `Faili ${n} kwenye folda`, already: (n: number) => `${n} tayari zimepakiwa`,
      toUpload: (n: number) => `${n} za kupakia`,
      start: "Anza kupakia", stop: "Simamisha",
      pause: "Sitisha", resume: "Endelea kupakia",
      pausedNote: (when: string, n: number) => `Upakiaji umesitishwa (${when}): faili ${n} zimebaki.`,
      interruptedNote: (when: string, n: number) => `Upakiaji ulikatizwa (${when}) programu ilipofungwa: faili ${n} zimebaki.`,
      nOfM: (i: number, n: number) => `${i} kati ya ${n}:`,
      uploadedN: (n: number) => `${n} zimepakiwa`, failedN: (n: number) => `, ${n} zimeshindwa`,
      tooLarge: (size: string) => `ni kubwa mno kwa seva ya wavuti ya hazina (${size}). Msimamizi wake anaweza kuongeza kikomo (nginx: client_max_body_size).`,
      speedWindow: (rate: string) => `Kasi: ${rate} (wastani wa dakika 2 zilizopita)`, speedStart: (rate: string) => `Kasi: ${rate} (wastani tangu mwanzo)`,
      eta: (d: string, at: string) => `Zimebaki takriban ${d}: itamalizika karibu saa ${at}`, etaSoon: (at: string) => `Itamalizika ndani ya chini ya dakika moja, karibu saa ${at}`, unitH: "saa", unitMin: "dak.",
      bytesOf: (a: string, b: string) => `${a} kati ya ${b}`, noHandle: "(hakuna handle)",
      noCollections: "Umeingia, lakini akaunti hii haiwezi kuweka kwenye mkusanyiko wowote. Muombe msimamizi wa hazina ruhusa ya kuweka (au ya msimamizi wa mkusanyiko).",
      checking: "Inakagua kilichopo tayari kwenye mkusanyiko…", exists: "tayari kipo kwenye mkusanyiko", awaiting: "kinasubiri kukaguliwa",
      checkingRepo: "Inahakiki hazina yote kutafuta faili ambazo tayari zipo… (dakika chache)", existsElsewhere: "tayari iko kwenye hazina (mkusanyiko mwingine)",
      elsewhereAsk: (n: number, m: number, ex: string) => `Faili ${n} kati ya ${m} za kupakia zinaonekana kuwa tayari ziko kwenye hazina, katika mikusanyiko mingine (kwa mfano baada ya kuelezwa): ${ex}. Uziruke? Kuzipakia tena kungeunda nakala mbili.`,
      skipThem: "Ziruke", uploadAnyway: "Zipakie hata hivyo",
      retrying: "Tatizo la muda, inajaribu tena:", repaired: "faili limeongezwa kwenye kipengele kilichopo",
      secondPass: "Itajaribu tena faili zilizoshindwa baada ya dakika moja…",
      finished: "Imekamilika.", stopped: "Imesitishwa. \"Endelea kupakia\" huendelea ulipoishia, hata baada ya kufunga programu.",
      stopping: "Inasitisha baada ya faili la sasa…",
      loginFailed: "Kuingia kumeshindwa: hakiki barua pepe na nenosiri.",
      connectFailed: "Haiwezi kufikia hazina: hakiki anwani na muunganisho wa intaneti.",
      details: "Maelezo",
      updateAvailable: (v: string) => `Toleo ${v} linapatikana.`, updateNow: "Sasisha sasa",
      updating: (pct: number) => `Inapakua sasisho… ${pct}%`, updateAfterRun: "Unaweza kusasisha upakiaji, ukaguzi au usajili utakapokamilika.",
      updateFailed: "Sasisho halikuweza kusakinishwa:", version: "Toleo",
      checkUpdates: "Angalia masasisho", checkingUpdates: "Inaangalia…", upToDate: "Una toleo jipya zaidi.",
      checkFailed: "Haikuweza kuangalia masasisho:",
      telemetry: "Washa telemetria",
      telemetryHint: "Hutuma data ya matumizi kwa watengenezaji wa programu (Open Development and Education): kuingia (seva na barua pepe, kamwe si nenosiri), jina la folda, majina ya faili, vichwa, sifa za PDF, upakiaji uliofanikiwa na ulioshindwa pamoja na ujumbe wa makosa, na ukaguzi na usajili wa DOI pamoja na ujumbe wa makosa na mipangilio ya Crossref (kamwe si nenosiri la Crossref). Kamwe si faili zenyewe.",
      consentTitle: "Saidia kuboresha DSpace Upload na uturuhusu kukusaidia inapohitajika",
      consentLead: "Je, programu inaweza kutuma data ya matumizi? Hii inatusaidia kuona kama upakiaji unafanya kazi, na kurekebisha matatizo mapema.",
      consentYes: "Ndiyo, tuma data ya matumizi", consentNo: "Hapana, asante",
      consentNote: "Unaweza kubadilisha hili wakati wowote kwa kisanduku kilicho chini ya dirisha.",
      remember: "Kumbuka nenosiri kwenye kompyuta hii",
      tabLogin: "Ingia",
      loginFirst: "Ingia kwanza.",
      tabUpload: "Pakia",
      tabDoi: "DOI za Crossref",
      doiLead: "Tafuta vipengele visivyo na DOI (Hakiki: haibadilishi chochote). Kisha sajili DOI kwa tasnifu zenye metadata kamili (Sajili). Jaribu Sajili kwanza kwenye mfumo wa majaribio wa Crossref.",
      crSettings: "Mipangilio ya Crossref",
      crTest: "Mfumo wa majaribio (test.crossref.org): hakuna kinachochapishwa na DSpace haibadilishwi",
      crLive: "Mfumo halisi: DOI husajiliwa na kuongezwa kwenye vipengele katika DSpace",
      crPrefix: "Kiambishi awali cha DOI",
      crStem: "Mwanzo wa kiambishi tamati cha DOI",
      crUser: "Jina la mtumiaji la Crossref",
      crPassword: "Nenosiri la Crossref",
      crDepositor: "Jina la mwasilishaji",
      crEmail: "Barua pepe ya mwasilishaji",
      crInstitution: "Taasisi (kwa tasnifu)",
      save: "Hifadhi",
      saved: "Imehifadhiwa.",
      scope: "Vipengele katika",
      wholeRepo: "hazina yote",
      kinds: "Vipengele vipi",
      kAll: "Vyote",
      kArticles: "Makala pekee",
      kTheses: "Tasnifu pekee",
      check: "Hakiki",
      register: "Sajili DOI",
      atMost: "kwa kiwango cha juu",
      saveReport: "Hifadhi ripoti (CSV)",
      settingsMissing: "Jaza na uhifadhi mipangilio ya Crossref kwanza.",
      depositing: "Inatuma kwa Crossref…",
      waitingCr: "Inasubiri matokeo ya Crossref (inaweza kuchukua dakika chache)…",
      st_has_doi: "tayari ina DOI",
      st_match: "imepatikana kwenye Crossref",
      st_possible: "huenda iko kwenye Crossref (hakiki mwenyewe)",
      st_none: "haiko kwenye Crossref",
      st_ready: "tayari kwa DOI",
      st_not_ready: "inakosa",
      st_unsupported: "aina bado haitumiki",
      st_lookup_failed: "utafutaji wa Crossref umeshindwa",
      st_registered: "DOI imesajiliwa",
      st_test_ok: "imekubaliwa na mfumo wa majaribio",
      st_failed: "imeshindwa",
      st_pending: "Crossref haijamaliza",
      update: "Sasisha rekodi za Crossref", updLimit: "Rekodi za kusasisha, kwa kiwango cha juu", updateOn: "Sasisha rekodi kwenye",
      st_updated: "rekodi ya Crossref imesasishwa", st_outdated: "rekodi ya Crossref imepitwa na wakati",
      iUpdate: "Kwa tasnifu ambazo tayari zina DOI chini ya kiambishi chako kwenye DSpace, programu hulinganisha rekodi ya Crossref na DSpace (waandishi, kichwa, mwaka, ukurasa wa kutua, muhtasari). DSpace ndiyo sahihi: kwenye mfumo halisi, rekodi inayotofautiana hutumwa tena kwa DOI ileile, zisizozidi idadi hii kwa kila mzunguko. Hakuna DOI mpya zinazoundwa wala DSpace haibadilishwi. Kwenye mfumo wa majaribio tofauti huorodheshwa tu. Hakiki pia huzionyesha.",
      confirmUpdate: (n: number) => `Tuma hadi rekodi ${n} zilizosahihishwa kwenye mfumo halisi wa Crossref? Kila moja hubadilisha rekodi iliyo Crossref kwa metadata ya DSpace. Hakuna DOI mpya zinazoundwa.`,
      searchTitles: "Tafuta kwanza kichwa kilekile kwenye Crossref", st_not_searched: "hakuna DOI kwenye DSpace (Crossref haikutafutwa)",
      iSearchTitles: "Kwa vipengele visivyo na DOI, programu hutafuta kwenye Crossref kwa kichwa na mwandishi wa kwanza. Kisha Sajili huruka kila tasnifu yenye kichwa kinachofanana huko, hata kama huenda tu ni kazi ileile. Usiweke alama ikiwa nakala rudufu na DOI za kwingine hushughulikiwa kabla vipengele havijafika DSpace. Programu hukagua kila mara kama DOI iliyopo tayari kwenye DSpace, au ile ambayo kipengele kingepata, imesajiliwa. Haina alama kila programu inapoanza.",
      confirmNoSearch: "Vichwa vilevile havitatafutwa kwanza kwenye Crossref.",
      regLimit: "Tasnifu za kusajili, kwa kiwango cha juu",
      checkNote: "Hakiki: hakuna kinachobadilishwa, wala kwenye Crossref wala kwenye DSpace.",
      registerOn: "Sajili kwenye",
      st_uncatalogued: "imepakiwa, bado haijaorodheshwa (hakuna mwandishi; kichwa ni jina la faili)",
      st_unknown_type: "hakuna dc.type, na haionekani kuwa tasnifu",
      crExample: (d: string) => `DOI zitakuwa kama ${d}`,
      itemNofM: (i: number, n: number) => `Kipengele ${i} kati ya ${n}`,
      confirmLive: (n: number) => `Sajili hadi DOI ${n} kwenye mfumo halisi wa Crossref na uziongeze kwenye vipengele katika DSpace? DOI ni za kudumu.`,
      moreInfo: "Maelezo zaidi",
      iRepository: "Anwani ya hazina ya DSpace, kama unavyoifungua kwenye kivinjari, kwa mfano https://repository.ub.edu.bi. Programu inaongeza /server/api yenyewe.",
      iRemember: "Manenosiri ya DSpace na Crossref yanahifadhiwa kwenye faili la mipangilio la programu kwenye kompyuta hii, na yanasomeka na akaunti yako tu. Usichague hili kwenye kompyuta inayotumiwa na watu wengi: nenosiri la Crossref litahifadhiwa tu hadi programu ifungwe.",
      iCollection: "Ni mikusanyiko tu ambayo akaunti hii inaruhusiwa kuwasilisha ndani yake inayoonyeshwa. Ukikosa mmoja, omba ruhusa ya kuwasilisha kwa msimamizi wa hazina.",
      iFolder: "Kila faili kwenye folda na folda zake ndogo hupakiwa; faili zilizofichwa na za mfumo (Thumbs.db, desktop.ini, faili za ~$) zinarukwa. Maelezo ya kila kipengee yanaonyesha kilitoka kwenye faili gani, na programu huweka orodha ya ilichopakia (.dspace-upload-ledger.jsonl, ndani ya folda, ambayo lazima iweze kuandikwa), kwa hivyo hakuna faili linalopakiwa mara mbili: unaweza kusimamisha na kuanza tena wakati wowote. Faili lililobadilika baada ya kupakiwa huripotiwa, halipakiwi tena.",
      iCrSystem: "Tumia mfumo wa majaribio kwanza: unakagua rekodi kama mfumo halisi, lakini hauchapishi chochote wala haubadilishi DSpace. Hamia mfumo halisi tu baada ya jaribio kufanikiwa.",
      iCrPrefix: "Kiambishi awali cha DOI cha shirika lako, kinachotolewa na Crossref pamoja na uanachama. Kinaanza na 10. (kwa mfano 10.12345).",
      iCrStem: "Mwanzo wa kila DOI baada ya kiambishi awali, ili kutenganisha DOI hizi na nyingine zenye kiambishi hicho hicho. Namba ya handle ya kipengee huongezwa: kiambishi/mwanzo.namba. DOI iliyosajiliwa kwenye mfumo halisi haiwezi kubadilishwa.",
      iCrUser: "Jina la kuingia kwenye mfumo wa uwasilishaji wa Crossref. Kwa akaunti ya jukumu, jina la jukumu. Kwa akaunti binafsi, barua pepe yako, mkwaju na jukumu: mimi@mfano.org/jukumulangu.",
      iCrDepositor: "Anayetuma rekodi (mtu au maktaba), kama Crossref inavyoonyesha kwenye ripoti zake.",
      iCrEmail: "Crossref hutuma matokeo ya kila kundi kwa anwani hii, pamoja na makosa yoyote.",
      iCrInstitution: "Taasisi inayotoa shahada, inayoandikwa kwenye kila rekodi ya tasnifu. Kitivo au taasisi iliyo kwenye dc.publisher ya kipengee huongezwa kama idara.",
      iScope: "Hazina yote, au mmoja wa mikusanyiko ambayo akaunti hii inaruhusiwa kuwasilisha ndani yake.",
      iKinds: "Aina inatoka kwenye dc.type ya kipengee; bila hiyo, \"thesis?\" ni makisio kutoka kwenye kichwa. Aina zote zinaweza kutafutwa kwenye Crossref; kwa sasa ni tasnifu tu ambazo dc.type yake inasema hivyo zinazoweza kusajiliwa.",
      iCheck: "Hakiki huorodhesha vipengee vyenye DOI na visivyo na DOI, na kinachokosekana kwenye tasnifu. Utafutaji kwa kichwa ukiwekwa alama, pia hutafuta kwenye Crossref kila kipengee kisicho na DOI, kwa kichwa, waandishi na mwaka. Huandika ripoti unayoweza kuhifadhi kama CSV. \"Imepatikana kwenye Crossref\" inamaanisha ulinganifu wa karibu: huenda kazi hiyo tayari ina DOI kutoka kwa mchapishaji wake.",
      iRegLimit: "Sajili hutuma tasnifu zisizozidi idadi hii kwa kila mzunguko, kwa makundi ya 20, na husubiri jibu la Crossref kwa kila kundi (kwa kawaida dakika chache). Tasnifu zisizo na mwandishi, mwaka au handle zinarukwa, na, utafutaji kwa kichwa ukiwekwa alama, zile ambazo Crossref inaonekana kuzijua tayari. Anza na idadi ndogo. Vipengee vya faragha au vilivyoondolewa, na tasnifu ambazo sehemu ya mwandishi ina kitu kingine zaidi ya majina (kama maelezo ya msimamizi), havisajiliwi.",
      crUserBad: "Jina la mtumiaji la Crossref halijaandikwa ipasavyo. Jina binafsi ni barua pepe yako, mkwaju na jukumu, kwa mfano mimi@mfano.org/jukumulangu.",
      st_doi_not_registered: "ina DOI ya kiambishi chako ambayo haijasajiliwa",
      st_doi_conflict: "DOI imesajiliwa kwa ukurasa mwingine",
      st_not_sent: "haijatumwa (imesimamishwa)",
      changed: "tayari iko kwenye mkusanyiko, lakini faili limebadilika tangu hapo: halipakiwi tena",
      pdfOnly: "Kiendelezi cha PDF pekee",
      iPdfOnly: "Likichaguliwa: faili ambazo majina yake yanaishia na .pdf tu (herufi kubwa au ndogo, kama .PDF) ndizo zinazohesabiwa na kupakiwa; faili nyingine kwenye folda zinaachwa. Liondoe ili kupakia kila faili.",
      testSession: "Kipindi cha majaribio: mfumo halisi wa Crossref umezimwa, na data ya matumizi imewekwa alama ya majaribio.",
      titleUpdate: (v: string) => `sasisho ${v} linapatikana`,
      folderFixed: "(imewekwa programu ilipoanzishwa; haiwezi kubadilishwa hapa)",
      startupError: "Mstari wa amri:",
      stoppingDoi: "Inasimama: hakuna kitu kingine kinachotumwa kwa Crossref. Kundi lililokwisha tumwa haliwezi kurudishwa.",
    },
    ar: {
      lead: "يرفع ملفات PDF الموجودة في مجلد (أو كل الملفات إذا أُلغي تحديد «امتداد PDF فقط») إلى مجموعة في DSpace. يأخذ كل عنصر اسم الملف عنوانًا له، وتاريخ آخر تعديل للملف وصفًا له. وفي ملفات PDF، يُحتفظ أيضًا بالسنة والكلية المكتوبتين في خصائص الملف (الموضوع والكلمات المفتاحية). إذا تطلّب نموذج المجموعة تاريخًا ونوعًا، يُملآن مؤقتًا بالقيمتين 2211 و\"Other\" لتصحيحهما لاحقًا.",
      repository: "المستودع", email: "البريد الإلكتروني", password: "كلمة المرور",
      login: "تسجيل الدخول", connecting: "جارٍ الاتصال…", ub: "Université du Burundi", pickDefault: "اختر إعدادًا افتراضيًا…", demo: "خادم العرض التجريبي",
      // the item types in Check and Register, and the colon after a value (French: a narrow no-break space before it)
      kindNames: {"thesis": "أطروحة", "thesis?": "أطروحة؟", "article": "مقال", "other": "نوع آخر", "unknown": "بلا نوع"} as Record<string, string>,
      colon: ": ",
      demoHint: "خادم العرض التجريبي (demo.dspace.org) عام ويُعاد ضبطه بانتظام: جرّبه بملفات تجريبية فقط، ولا تستخدم أبدًا وثائق حقيقية.",
      loggedInAs: "تم تسجيل الدخول باسم", logout: "تسجيل الخروج", collection: "المجموعة",
      chooseFolder: "اختيار مجلد…", noFolder: "لم يُختر أي مجلد",
      inFolder: (n: number) => `${n} ملفات في المجلد`, already: (n: number) => `${n} مرفوعة مسبقًا`,
      toUpload: (n: number) => `${n} للرفع`,
      start: "بدء الرفع", stop: "إيقاف",
      pause: "إيقاف مؤقت", resume: "استئناف الرفع",
      pausedNote: (when: string, n: number) => `الرفع متوقف مؤقتًا (${when}): بقي ${n} من الملفات.`,
      interruptedNote: (when: string, n: number) => `انقطع الرفع (${when}) عند إغلاق التطبيق: بقي ${n} من الملفات.`,
      nOfM: (i: number, n: number) => `${i} من ${n}:`,
      uploadedN: (n: number) => `${n} مرفوعة`, failedN: (n: number) => `، ${n} فشلت`,
      tooLarge: (size: string) => `أكبر من أن يقبله خادم الويب الخاص بالمستودع (${size}). يمكن لمسؤوله رفع الحدّ (nginx: client_max_body_size).`,
      speedWindow: (rate: string) => `السرعة: ${rate} (متوسط آخر دقيقتين)`, speedStart: (rate: string) => `السرعة: ${rate} (المتوسط منذ البداية)`,
      eta: (d: string, at: string) => `يتبقى نحو ${d}: ينتهي حوالي ${at}`, etaSoon: (at: string) => `ينتهي خلال أقل من دقيقة، حوالي ${at}`, unitH: "س", unitMin: "د",
      bytesOf: (a: string, b: string) => `${a} من ${b}`, noHandle: "(بلا معرّف handle)",
      noCollections: "تم تسجيل الدخول، لكن هذا الحساب لا يستطيع الإيداع في أي مجموعة. اطلب من مسؤول المستودع صلاحيات الإيداع (أو صلاحيات مسؤول المجموعة).",
      checking: "جارٍ التحقق مما هو موجود في المجموعة…", exists: "موجود مسبقًا في المجموعة", awaiting: "بانتظار المراجعة",
      checkingRepo: "جارٍ التحقق من المستودع كله بحثًا عن ملفات موجودة… (بضع دقائق)", existsElsewhere: "موجود بالفعل في المستودع (مجموعة أخرى)",
      elsewhereAsk: (n: number, m: number, ex: string) => `يبدو أن ${n} من أصل ${m} ملفًا للرفع موجودة بالفعل في المستودع، في مجموعات أخرى (مثلًا بعد وصفها): ${ex}. هل تريد تخطيها؟ رفعها مرة أخرى سيُنشئ نسخًا مكررة.`,
      skipThem: "تخطيها", uploadAnyway: "رفعها على أي حال",
      retrying: "مشكلة مؤقتة، جارٍ إعادة المحاولة:", repaired: "أُضيف الملف إلى العنصر الموجود",
      secondPass: "ستُعاد محاولة الملفات الفاشلة بعد دقيقة…",
      finished: "انتهى.", stopped: "متوقف مؤقتًا. يتابع «استئناف الرفع» من حيث توقّف، حتى بعد إغلاق التطبيق.",
      stopping: "جارٍ الإيقاف المؤقت بعد الملف الحالي…",
      loginFailed: "فشل تسجيل الدخول: تحقّق من البريد الإلكتروني وكلمة المرور.",
      connectFailed: "تعذّر الوصول إلى المستودع: تحقّق من العنوان ومن الاتصال بالإنترنت.",
      details: "التفاصيل",
      updateAvailable: (v: string) => `الإصدار ${v} متاح.`, updateNow: "التحديث الآن",
      updating: (pct: number) => `جارٍ تنزيل التحديث… ${pct}%`, updateAfterRun: "يمكنك التحديث عند انتهاء الرفع أو التحقق أو التسجيل.",
      updateFailed: "تعذّر تثبيت التحديث:", version: "الإصدار",
      checkUpdates: "البحث عن تحديثات", checkingUpdates: "جارٍ البحث…", upToDate: "لديك أحدث إصدار.",
      checkFailed: "تعذّر البحث عن تحديثات:",
      telemetry: "تفعيل القياس عن بُعد",
      telemetryHint: "يرسل بيانات الاستخدام إلى مطوّري التطبيق (Open Development and Education): عمليات تسجيل الدخول (الخادم والبريد الإلكتروني، وليس كلمة المرور أبدًا)، واسم المجلد، وأسماء الملفات، والعناوين، وخصائص ملفات PDF، ونجاح الرفع وفشله مع رسائل الخطأ، وعمليات التحقق من معرّفات DOI وتسجيلها مع رسائل الخطأ وإعدادات Crossref (وليس كلمة مرور Crossref أبدًا). وليس الملفات نفسها أبدًا.",
      consentTitle: "ساعدنا في تحسين DSpace Upload واسمح لنا بدعمك عند الحاجة",
      consentLead: "هل يمكن للتطبيق إرسال بيانات الاستخدام؟ يساعدنا ذلك على التحقق من أن عمليات الرفع تعمل، وعلى إصلاح المشكلات بسرعة أكبر.",
      consentYes: "نعم، أرسل بيانات الاستخدام", consentNo: "لا، شكرًا",
      consentNote: "يمكنك تغيير ذلك في أي وقت من خلال المربع أسفل النافذة.",
      remember: "تذكّر كلمة المرور على هذا الحاسوب",
      tabLogin: "تسجيل الدخول",
      loginFirst: "سجّل الدخول أولًا.",
      tabUpload: "الرفع",
      tabDoi: "معرّفات DOI من Crossref",
      doiLead: "ابحث عن العناصر التي ليس لها معرّف DOI (تحقّق: لا يغيّر شيئًا). ثم سجّل معرّفات DOI للأطروحات المكتملة البيانات الوصفية (تسجيل). جرّب التسجيل أولًا على نظام الاختبار في Crossref.",
      crSettings: "إعدادات Crossref",
      crTest: "نظام الاختبار (test.crossref.org): لا يُنشر شيء ولا يتغيّر DSpace",
      crLive: "النظام الفعلي: تُسجَّل معرّفات DOI وتُضاف إلى العناصر في DSpace",
      crPrefix: "بادئة DOI",
      crStem: "بداية لاحقة DOI",
      crUser: "اسم مستخدم Crossref",
      crPassword: "كلمة مرور Crossref",
      crDepositor: "اسم المودِع",
      crEmail: "البريد الإلكتروني للمودِع",
      crInstitution: "المؤسسة (للأطروحات)",
      save: "حفظ",
      saved: "تم الحفظ.",
      scope: "العناصر في",
      wholeRepo: "المستودع كله",
      kinds: "أي العناصر",
      kAll: "الكل",
      kArticles: "المقالات فقط",
      kTheses: "الأطروحات فقط",
      check: "تحقّق",
      register: "تسجيل معرّفات DOI",
      atMost: "بحدّ أقصى",
      saveReport: "حفظ التقرير (CSV)",
      settingsMissing: "املأ إعدادات Crossref واحفظها أولًا.",
      depositing: "جارٍ الإرسال إلى Crossref…",
      waitingCr: "في انتظار نتيجة Crossref (قد يستغرق ذلك بضع دقائق)…",
      st_has_doi: "لديه معرّف DOI بالفعل",
      st_match: "موجود في Crossref",
      st_possible: "ربما موجود في Crossref (تحقّق يدويًا)",
      st_none: "غير موجود في Crossref",
      st_ready: "جاهز لمعرّف DOI",
      st_not_ready: "ينقصه",
      st_unsupported: "النوع غير مدعوم بعد",
      st_lookup_failed: "فشل البحث في Crossref",
      st_registered: "تم تسجيل DOI",
      st_test_ok: "قبِله نظام الاختبار",
      st_failed: "فشل",
      st_pending: "لم ينتهِ Crossref بعد",
      update: "تحديث سجلات Crossref", updLimit: "عدد السجلات المراد تحديثها، بحدّ أقصى", updateOn: "تحديث السجلات على",
      st_updated: "تم تحديث سجل Crossref", st_outdated: "سجل Crossref قديم",
      iUpdate: "بالنسبة للأطروحات التي لها في DSpace معرّف DOI ضمن بادئتك، يقارن التطبيق سجل Crossref بسجل DSpace (المؤلفون والعنوان والسنة وصفحة الوصول والملخص). يُعتمد DSpace مرجعًا: على النظام الفعلي يُعاد إرسال السجل المختلف بالمعرّف نفسه، بهذا العدد على الأكثر في كل تشغيل. لا تُنشأ معرّفات جديدة ولا يتغيّر DSpace. على نظام الاختبار تُعرض الاختلافات فقط. ويُظهرها «تحقق» أيضًا.",
      confirmUpdate: (n: number) => `هل تريد إرسال ما يصل إلى ${n} من السجلات المصحّحة إلى نظام Crossref الفعلي؟ يحلّ كل منها محل سجل Crossref ببيانات DSpace الوصفية. لا تُنشأ معرّفات DOI جديدة.`,
      searchTitles: "البحث أولًا عن العنوان نفسه في Crossref", st_not_searched: "لا معرّف DOI في DSpace (لم يُبحث في Crossref)",
      iSearchTitles: "بالنسبة للعناصر التي ليس لها معرّف DOI، يبحث التطبيق في Crossref بالعنوان والمؤلف الأول. وعندها يتخطى «تسجيل» كل أطروحة لها عنوان مشابه هناك، حتى إن كان مجرد احتمال أنها العمل نفسه. اتركه غير محدّد إذا كانت النسخ المكررة ومعرّفات DOI الصادرة من جهات أخرى تُعالَج قبل وصول العناصر إلى DSpace. يُتحقَّق دائمًا مما إذا كان المعرّف الموجود في DSpace، أو الذي سيحصل عليه العنصر، مسجّلًا. غير محدّد عند كل تشغيل.",
      confirmNoSearch: "لن يُبحث أولًا عن العناوين نفسها في Crossref.",
      regLimit: "عدد الأطروحات المراد تسجيلها، بحدّ أقصى",
      checkNote: "تحقّق: لا يتغيّر شيء، لا في Crossref ولا في DSpace.",
      registerOn: "التسجيل على",
      st_uncatalogued: "مرفوع، ولم يُفهرس بعد (لا مؤلف؛ العنوان هو اسم الملف)",
      st_unknown_type: "لا يوجد dc.type، ولا يبدو أنه أطروحة",
      crExample: (d: string) => `ستكون معرّفات DOI بالشكل ${d}`,
      itemNofM: (i: number, n: number) => `العنصر ${i} من ${n}`,
      confirmLive: (n: number) => `هل تريد تسجيل ما يصل إلى ${n} من معرّفات DOI على نظام Crossref الفعلي وإضافتها إلى العناصر في DSpace؟ معرّفات DOI دائمة.`,
      moreInfo: "مزيد من المعلومات",
      iRepository: "عنوان مستودع DSpace كما تفتحه في المتصفح، مثل https://repository.ub.edu.bi. يضيف التطبيق ‎/server/api‎ بنفسه.",
      iRemember: "تُحفظ كلمتا مرور DSpace وCrossref في ملف إعدادات التطبيق على هذا الحاسوب، ولا يقرؤه إلا حساب المستخدم الخاص بك. لا تحدد هذا الخيار على حاسوب مشترك: عندها تُحفظ كلمة مرور Crossref حتى إغلاق التطبيق فقط.",
      iCollection: "لا تظهر إلا المجموعات التي يحق لهذا الحساب الإيداع فيها. إذا كانت إحداها مفقودة، فاطلب صلاحية الإيداع من مسؤول المستودع.",
      iFolder: "يُرفع كل ملف في المجلد ومجلداته الفرعية، وتُتخطى الملفات المخفية وملفات النظام (Thumbs.db وdesktop.ini وملفات ~$). يذكر وصف كل عنصر الملف الذي جاء منه، ويحتفظ التطبيق بقائمة بما رفعه (‎.dspace-upload-ledger.jsonl‎ داخل المجلد، ويجب أن يكون قابلًا للكتابة)، فلا يُرفع أي ملف مرتين: يمكنك الإيقاف والاستئناف في أي وقت. الملف الذي تغيّر بعد رفعه يُبلَّغ عنه ولا يُرفع مرة أخرى.",
      iCrSystem: "استخدم نظام الاختبار أولًا: فهو يتحقق من السجلات كما يفعل النظام الفعلي، لكنه لا ينشر شيئًا ولا يغيّر DSpace. انتقل إلى النظام الفعلي فقط بعد نجاح تجربة على نظام الاختبار.",
      iCrPrefix: "بادئة DOI الخاصة بمؤسستك، تمنحها Crossref مع العضوية. تبدأ بـ ‎10.‎ (مثل ‎10.12345‎).",
      iCrStem: "بداية كل DOI بعد البادئة، لتمييز هذه المعرّفات عن غيرها تحت البادئة نفسها. يُضاف رقم الـ handle الخاص بالعنصر: البادئة/البداية.الرقم. لا يمكن تغيير DOI بعد تسجيله على النظام الفعلي.",
      iCrUser: "اسم الدخول إلى نظام الإيداع في Crossref. لحساب الدور: اسم الدور. للحساب الشخصي: بريدك الإلكتروني ثم شرطة مائلة ثم الدور: ‎me@example.org/myrole‎.",
      iCrDepositor: "الجهة التي ترسل السجلات (شخص أو المكتبة)، كما تظهر في تقارير Crossref.",
      iCrEmail: "ترسل Crossref نتيجة كل دفعة إلى هذا العنوان، بما في ذلك أي أخطاء.",
      iCrInstitution: "المؤسسة المانحة للشهادة، وتُكتب في كل سجل أطروحة. وتُضاف الكلية أو المعهد الوارد في dc.publisher للعنصر بوصفه القسم.",
      iScope: "المستودع كله، أو إحدى المجموعات التي يحق لهذا الحساب الإيداع فيها.",
      iKinds: "يُؤخذ النوع من dc.type للعنصر؛ وبدونه فإن «thesis?» تخمين من العنوان. يمكن البحث عن كل الأنواع في Crossref، أما التسجيل فمتاح حاليًا للأطروحات التي يذكر dc.type أنها كذلك فقط.",
      iCheck: "يسرد «تحقق» العناصر التي لها DOI والتي ليس لها، وما ينقص الأطروحات. وإذا كان البحث بالعنوان محددًا، يبحث أيضًا في Crossref عن كل عنصر بلا DOI، بالعنوان والمؤلفين والسنة. ويُعدّ تقريرًا يمكنك حفظه بصيغة CSV. «موجود في Crossref» يعني تطابقًا قريبًا: من المرجح أن للعمل DOI من ناشره بالفعل.",
      iRegLimit: "يرسل «تسجيل» هذا العدد من الأطروحات على الأكثر في كل تشغيل، في دفعات من 20، وينتظر رد Crossref على كل دفعة (عادةً بضع دقائق). تُتخطى الأطروحات التي ينقصها مؤلف أو سنة أو handle، وكذلك التي يبدو أن Crossref تعرفها إذا كان البحث بالعنوان محددًا. ابدأ بعدد صغير. لا تُسجَّل العناصر الخاصة أو المسحوبة، ولا الأطروحات التي يحتوي حقل المؤلف فيها على شيء غير الأسماء (مثل ملاحظة عن المشرف).",
      crUserBad: "اسم مستخدم Crossref غير مكتوب بشكل صحيح. اسم الدخول الشخصي هو بريدك الإلكتروني ثم شرطة مائلة ثم الدور، مثل ‎me@example.org/myrole‎.",
      st_doi_not_registered: "لديه DOI ببادئتك لكنه غير مسجَّل",
      st_doi_conflict: "معرّف DOI مسجَّل لصفحة أخرى",
      st_not_sent: "لم يُرسل (أُوقف)",
      changed: "موجود في المجموعة، لكن الملف تغيّر منذ ذلك الحين: لم يُرفع مرة أخرى",
      pdfOnly: "امتداد PDF فقط",
      iPdfOnly: "عند تحديده: لا تُحتسب ولا تُرفع إلا الملفات التي ينتهي اسمها بـ ‎.pdf‎ (بأحرف كبيرة أو صغيرة، مثل ‎.PDF‎)، وتُترك بقية ملفات المجلد. ألغِ التحديد لرفع كل الملفات.",
      testSession: "جلسة اختبار: النظام الفعلي لـ Crossref معطَّل، وتُعلَّم بيانات الاستخدام على أنها اختبار.",
      titleUpdate: (v: string) => `التحديث ${v} متاح`,
      folderFixed: "(حُدِّد عند تشغيل التطبيق؛ ولا يمكن تغييره هنا)",
      startupError: "سطر الأوامر:",
      stoppingDoi: "جارٍ الإيقاف: لن يُرسل شيء آخر إلى Crossref. ولا يمكن استرجاع دفعة أُرسلت بالفعل.",
    },
  };
  type Lang = keyof typeof T;
  type Key = { [K in keyof typeof T.en]: (typeof T.en)[K] extends string ? K : never }[keyof typeof T.en];
  // the menu: each language named in itself
  const LANGS: { code: Lang; name: string }[] = [
    { code: "en", name: "English" }, { code: "fr", name: "Français" }, { code: "es", name: "Español" },
    { code: "pt", name: "Português" }, { code: "sw", name: "Kiswahili" }, { code: "ar", name: "العربية" },
  ];
  const RTL: Lang[] = ["ar"];
  const sysLang = navigator.language.toLowerCase().slice(0, 2);
  const startLang = (localStorage.getItem("lang") as Lang | null) ?? (sysLang in T ? (sysLang as Lang) : "en");
  let lang = $state<Lang>(startLang in T ? startLang : "en");
  let t = $derived(T[lang]);
  // the (i) notes: one open at a time; a click elsewhere or Escape closes it
  let openInfo = $state<string | null>(null);
  function toggleInfo(e: Event, text: string) {
    e.preventDefault(); // inside a <label>: do not focus the field
    e.stopPropagation();
    openInfo = openInfo === text ? null : text;
  }
  function setLang(l: Lang) { lang = l; localStorage.setItem("lang", l); }
  $effect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = RTL.includes(lang) ? "rtl" : "ltr";
  });

  // a message is a key (shown in the current language) and/or raw text from the server
  type Msg = { key?: Key; raw?: string };
  let message = $state<Msg | null>(null);
  // the Crossref DOI tab's own message: an upload can run (and finish) alongside a DOI run
  let doiMessage = $state<Msg | null>(null);
  function fromError(err: unknown): Msg {
    const raw = String(err);
    if (raw.startsWith("login failed")) return { key: "loginFailed" };
    if (raw.startsWith("connect:")) return { key: "connectFailed", raw };
    return { raw };
  }

  // remembered between runs, in the app's settings file (prefs.json; the password only if
  // "Remember the password" is ticked); older versions kept server and email in localStorage
  let base = $state(localStorage.getItem("base") ?? "https://repository.ub.edu.bi");
  let user = $state(localStorage.getItem("user") ?? "");
  let password = $state("");
  let remember = $state(true);
  type CrossrefPrefs = { live: boolean; prefix: string; stem: string; user: string; password: string;
                         depositor_name: string; email: string; institution: string };
  type Prefs = { dspace: { base: string; user: string; password: string; remember: boolean }; crossref: CrossrefPrefs };
  let prefs = $state<Prefs | null>(null);
  let cr = $state<CrossrefPrefs>({ live: false, prefix: "", stem: "dub", user: "", password: "", depositor_name: "", email: "", institution: "Université du Burundi" });
  let crSaved = $state(false);
  // the Crossref settings start open when something is missing; after that only the person
  // opens and closes them (not while they type: completing the last field used to close the
  // panel under their fingers)
  let account = $state<Account | null>(null);
  let collection = $state(localStorage.getItem("collection") ?? "");
  let folder = $state(localStorage.getItem("folder") ?? "");
  // from the command line (--folder, --test): a locked folder, a test session
  type Startup = { folder: string | null; test: boolean; error: string | null };
  let startupOpts = $state<Startup>({ folder: null, test: false, error: null });
  // only *.pdf files (any case); on unless the person turned it off
  let pdfOnly = $state(localStorage.getItem("pdfOnly") !== "off");
  let scan = $state<Scan | null>(null);
  let running = $state(false);
  let busy = $state(false);
  let log = $state<Progress[]>([]);
  // telemetry is opt-in (see TELEMETRY.md): nothing is sent until the person agrees on the
  // first-start screen (or later ticks the box at the bottom). A random installation id.
  let consent = $state<string | null>(localStorage.getItem("telemetry-consent"));
  let telemetry = $state(localStorage.getItem("telemetry-consent") !== null && localStorage.getItem("telemetry") === "on");
  if (!localStorage.getItem("install")) localStorage.setItem("install", crypto.randomUUID());
  const install = localStorage.getItem("install") ?? "";
  let teleStarted = false;
  function choose(yes: boolean) {
    consent = yes ? "yes" : "no";
    localStorage.setItem("telemetry-consent", consent);
    telemetry = yes;
  }
  $effect(() => {
    if (consent === null) return;
    localStorage.setItem("telemetry", telemetry ? "on" : "off");
    const started = telemetry && !teleStarted;
    if (started) teleStarted = true;
    invoke("set_telemetry", { enabled: telemetry, install, lang, started }).catch(() => {});
  });
  let current = $state<Progress | null>(null);
  // the upload last started, kept until it has finished: a paused upload, or one cut off when the
  // app was closed, is offered for Resume (after the next login too). The list of uploaded files
  // in the folder is what makes Resume continue where it left off.
  type Paused = { base: string; folder: string; collection: string; pdfOnly: boolean; at: string; status: "running" | "paused" };
  const readPaused = (): Paused | null => { try { return JSON.parse(localStorage.getItem("pausedUpload") ?? "null"); } catch { return null; } };
  let pausedRec = $state<Paused | null>(readPaused());
  function setPaused(p: Paused | null) {
    pausedRec = p;
    if (p) localStorage.setItem("pausedUpload", JSON.stringify(p)); else localStorage.removeItem("pausedUpload");
  }
  // the paused upload is the one now chosen (same server, collection and folder) and has files left
  let paused = $derived(!running && !!pausedRec && !!account && pausedRec.base === base && pausedRec.folder === folder
                        && pausedRec.collection === collection && !!scan && scan.todo.length > 0 ? pausedRec : null);
  // a file that failed in the first pass and worked in the second counts as uploaded, not failed
  let errors = $derived(log.filter((p) => p.status === "error" && !log.some((q) => q.file === p.file && q !== p && q.status !== "error")).length);
  let uploaded = $derived(log.filter((p) => p.status === "submitted" || p.status === "repaired").length);

  const mb = (b: number) => (b / 1e6).toFixed(1) + " MB";

  // Speed and estimated finish: a sample (time, bytes uploaded) at each file uploaded; the speed is
  // the average over the last 2 minutes (or since the start, in the first 2 minutes). Files skipped
  // as already there move the progress bar but are not counted as uploaded.
  const SPEED_WINDOW = 120_000;
  let samples: { t: number; up: number }[] = [];
  let upBytes = 0;
  let lastDone = 0;
  let runStart = 0;
  let speed = $state<{ bps: number; whole: boolean } | null>(null);
  function resetSpeed() {
    samples = []; upBytes = 0; lastDone = 0; runStart = Date.now(); speed = null;
  }
  function trackSpeed(p: Progress) {
    const delta = p.bytes_done - lastDone;
    lastDone = p.bytes_done;
    if (delta <= 0 || (p.status !== "submitted" && p.status !== "repaired")) return;
    upBytes += delta;
    const now = Date.now();
    samples.push({ t: now, up: upBytes });
    // the oldest sample still at least 2 minutes old is the window's start; else the run's start
    while (samples.length > 1 && now - samples[1].t >= SPEED_WINDOW) samples.shift();
    const whole = now - runStart < SPEED_WINDOW;
    const from = whole || samples.length < 2 ? { t: runStart, up: 0 } : samples[0];
    const secs = (now - from.t) / 1000;
    if (secs >= 1) speed = { bps: (upBytes - from.up) / secs, whole };
  }
  // a file's size, from the scan of the folder (for the "too large" message)
  const fileSize = (rel: string) => {
    const f = scan?.todo.find((x) => x.rel === rel);
    return f ? mb(f.size) : "?";
  };
  // dates and times: British order for English ("7 Dec 2026, 17:35"), a 24-hour clock everywhere
  const dateLocale = (l: string) => (l === "en" ? "en-GB" : l);
  const rateText = (bps: number) => (bps >= 1e6 ? (bps / 1e6).toFixed(1) + " MB/s" : Math.round(bps / 1e3) + " kB/s");
  function durText(secs: number) {
    const m = Math.round(secs / 60);
    return m < 60 ? `${m} ${t.unitMin}` : `${Math.floor(m / 60)} ${t.unitH} ${String(m % 60).padStart(2, "0")} ${t.unitMin}`;
  }
  function etaText(p: Progress, bps: number) {
    const left = (p.bytes_total - p.bytes_done) / bps;
    const at = new Date(Date.now() + left * 1000).toLocaleTimeString(dateLocale(lang), { hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
    return left < 60 ? t.etaSoon(at) : t.eta(durText(left), at);
  }

  // updates: checked at start, every UPDATE_HOURS while the app runs, and when an upload or a
  // Crossref run ends (people leave the app open for days); installing restarts the app, so it
  // is only offered when nothing is running, and only on a click
  let update = $state<Update | null>(null);
  let updatePct = $state<number | null>(null);
  let updateError = $state("");
  let appVersion = $state("");
  const REPO = "https://github.com/OpenDevEd/dspace-upload-app";
  // by hand: null = not asked, "checking", "latest", or an error text
  let checkState = $state<string | null>(null);
  const UPDATE_HOURS = 4;
  // a quiet check: says nothing when offline or when there is nothing new
  function quietCheck() {
    if (updatePct !== null) return; // an update is being installed
    check().then((u) => { if (u) update = u; }).catch(() => {});
  }
  // the window title says so too, so it is seen in the taskbar
  $effect(() => {
    const base = startupOpts.test ? "DSpace Upload — TEST" : "DSpace Upload";
    getCurrentWindow().setTitle(update ? `${base} · ${t.titleUpdate(update.version)}` : base).catch(() => {});
  });

  async function checkForUpdates() {
    checkState = "checking";
    try {
      update = await check();
      checkState = update ? null : "latest";
    } catch (err) {
      checkState = String(err);
    }
  }

  async function installUpdate() {
    if (!update || running || doiRunning) return;
    updateError = "";
    let total = 0, got = 0;
    try {
      await update.downloadAndInstall((e) => {
        if (e.event === "Started") total = e.data.contentLength ?? 0;
        if (e.event === "Progress") { got += e.data.chunkLength; updatePct = total ? Math.round((got / total) * 100) : 0; }
      });
      await relaunch();
    } catch (err) {
      updateError = String(err);
      updatePct = null;
    }
  }

  onMount(() => {
    invoke<Startup>("startup_options").then((st) => {
      startupOpts = st;
      if (st.folder) folder = st.folder; // not remembered: it is for this session only
      if (st.test) cr.live = false;
    });
    invoke<Prefs>("get_prefs").then((p) => {
      prefs = p;
      if (p.dspace.base) base = p.dspace.base;
      if (p.dspace.user) user = p.dspace.user;
      if (p.dspace.password) password = p.dspace.password;
      remember = p.dspace.remember || !p.dspace.base;
      cr = { ...cr, ...p.crossref, live: p.crossref.live && !startupOpts.test };
      // the University of Burundi chose "dub" (10.71105/dub.2461) over the app's first
      // default, "ubgsm", before any DOI was registered with it: a saved "ubgsm" becomes "dub"
      if (cr.stem.trim() === "ubgsm") cr.stem = "dub";
    }).catch(() => {});
    const unDoi = listen<DoiRow>("doi", (e) => onDoi(e.payload));
    getVersion().then((v) => (appVersion = v)).catch(() => {});
    check().then((u) => (update = u)).catch(() => {}); // offline or no release yet: say nothing
    const updateTimer = setInterval(quietCheck, UPDATE_HOURS * 3600_000);
    const un = listen<Progress>("progress", (e) => {
      const p = e.payload;
      current = p;
      trackSpeed(p);
      if (["submitted", "repaired", "error", "exists", "exists_elsewhere", "changed"].includes(p.status)) log = [p, ...log].slice(0, 500);
      if (p.status === "finished" || p.status === "cancelled") {
        running = false;
        if (p.status === "finished") setPaused(null);
        else if (pausedRec) setPaused({ ...pausedRec, status: "paused", at: new Date().toISOString() });
        message = { key: p.status === "finished" ? "finished" : "stopped" };
        rescan();
        quietCheck();
      }
    });
    return () => { un.then((f) => f()); unDoi.then((f) => f()); clearInterval(updateTimer); };
  });

  // DSpace's public demo and its published administrator account
  const DEMO = { base: "https://demo.dspace.org", user: "dspacedemo+admin@gmail.com", password: "dspace" };
  function useDemo() {
    base = DEMO.base;
    user = DEMO.user;
    password = DEMO.password;
  }

  // Université du Burundi: the address only; the person types their own login
  // "Pick default…" beside Repository: fill in a known server, then show the menu's label again
  function pickDefault(e: Event) {
    const sel = e.currentTarget as HTMLSelectElement;
    if (sel.value === "ub") useUB();
    else if (sel.value === "demo") useDemo();
    sel.value = "";
  }

  function useUB() {
    base = "https://repository.ub.edu.bi";
    // the university's Crossref details, where nothing else has been entered
    if (!cr.prefix.trim()) cr.prefix = "10.71105";
    if (!cr.stem.trim()) cr.stem = "dub";
    if (!cr.institution.trim()) cr.institution = "Université du Burundi";
    if (user === DEMO.user) user = "";
    if (password === DEMO.password) password = "";
  }

  async function login(e: Event) {
    e.preventDefault();
    busy = true; message = null; doiMessage = null;
    try {
      account = await invoke<Account>("login", { base, user, password });
      localStorage.setItem("base", base);
      localStorage.setItem("user", user);
      await savePrefs();
      mode = lastTab();
      // a paused (or cut-off) upload on this server: choose it again, on the Upload tab
      const pr = pausedRec;
      if (pr && pr.base === base && account.collections.some((c) => c.uuid === pr.collection)
          && (!startupOpts.folder || startupOpts.folder === pr.folder)) {
        folder = pr.folder; collection = pr.collection; pdfOnly = pr.pdfOnly;
        mode = "upload";
      }
      if (!account.collections.some((c) => c.uuid === collection)) collection = account.collections[0]?.uuid ?? "";
      if (account.collections.length === 0)
        message = { key: "noCollections" };
      await rescan();
    } catch (err) {
      message = fromError(err);
    } finally {
      busy = false;
    }
  }

  async function savePrefs() {
    const p: Prefs = { dspace: { base, user, password: remember ? password : "", remember }, crossref: { ...cr } };
    await invoke("set_prefs", { prefs: p });
    prefs = p;
  }

  // DOIs: Check (read-only) and Register, over a collection or the whole repository
  type Found = { verdict: string; similarity: number; doi: string; title: string; type: string; container: string; year: string };
  type DoiRow = { index: number; total: number; handle: string; title: string; kind: string; status: string;
                  doi: string | null; detail: string | null; found: Found | null };
  // tabs: Login, Upload, Crossref DOI. The app starts on Login; after login it goes to the
  // work tab used last
  let mode = $state<"login" | "upload" | "doi">("login");
  // the message of the tab shown
  let shown = $derived(mode === "doi" ? doiMessage : message);
  const lastTab = () => (localStorage.getItem("mode") === "doi" ? "doi" : "upload");
  $effect(() => { if (mode !== "login") localStorage.setItem("mode", mode); });
  let doiScope = $state("");
  let doiKinds = $state("all");
  let doiLimit = $state(20);
  let updLimit = $state(20);
  // "Check existing records and update them if needed": ticked at every start; unticking it is
  // not remembered
  // off by default: duplicates and DOIs from elsewhere are decided before items reach DSpace
  let doiSearch = $state(false);
  let doiRunning = $state(false);
  let doiRows = $state<DoiRow[]>([]);
  let doiCurrent = $state<DoiRow | null>(null);
  let doiCounts = $state<Record<string, number>>({});
  let doiReport = $state("");
  // what the shown results are from: a Check, or a Register on the test or live system
  let doiAction = $state<{ kind: "check" | "register" | "update"; live: boolean } | null>(null);
  const ITEM_STATUS = ["has_doi", "match", "possible", "none", "ready", "not_ready", "unsupported", "uncatalogued", "unknown_type", "lookup_failed",
                       "registered", "updated", "outdated", "test_ok", "failed", "pending", "doi_not_registered", "doi_conflict", "not_sent"];
  const stLabel = (st: string) => (t as Record<string, unknown>)["st_" + st] as string ?? st;
  // a personal Crossref login needs its role: email/role (email:role is accepted too)
  let crUserBad = $derived.by(() => {
    const u = cr.user.trim();
    if (!u.includes("@")) return false;
    const i = u.replace(":", "/").indexOf("/");
    return i < 0 || i === u.length - 1 || /\s/.test(u);
  });
  let crMissing = $derived(crUserBad || !/^10\.[^/]+$/.test(cr.prefix.trim()) || !cr.user.trim() || !cr.password || !cr.depositor_name.trim()
                           || !cr.email.trim() || !cr.institution.trim());
  let crExampleDoi = $derived(`${cr.prefix.trim() || "10.xxxxx"}/${cr.stem.trim() ? cr.stem.trim() + "." : ""}1095`);

  function onDoi(r: DoiRow) {
    if (ITEM_STATUS.includes(r.status)) {
      // during Register, an item is first listed as "ready" and then replaced by its result
      const i = r.status !== "ready" ? doiRows.findIndex((x) => x.handle === r.handle && x.status === "ready") : -1;
      if (i >= 0) {
        doiRows.splice(i, 1);
        doiCounts.ready = Math.max(0, (doiCounts.ready ?? 1) - 1);
      }
      doiRows = [r, ...doiRows].slice(0, 400);
      doiCounts[r.status] = (doiCounts[r.status] ?? 0) + 1;
    }
    doiCurrent = r;
    if (r.status === "finished" || r.status === "cancelled") {
      doiRunning = false;
      quietCheck();
    }
  }

  async function saveCrossref() {
    await savePrefs();
    crSaved = true;
    setTimeout(() => (crSaved = false), 2500);
  }

  // a run's limit as the backend takes it: a whole number, 1 or more
  const atMost = (n: unknown) => Math.max(1, Math.floor(Number(n) || 1));

  async function doiRun(kind: "check" | "register" | "update") {
    if (doiRunning || updatePct !== null) return; // a second click while the first is starting; or an update installing
    doiMessage = null;
    doiRunning = true;
    try {
      if (kind !== "check") {
        if (crUserBad) { doiMessage = { key: "crUserBad" }; return; }
        if (crMissing) { doiMessage = { key: "settingsMissing" }; return; }
        const question = kind === "update" ? t.confirmUpdate(atMost(updLimit)) : t.confirmLive(atMost(doiLimit)) + (doiSearch ? "" : " " + t.confirmNoSearch);
        if (cr.live && !(await ask(question, { title: "Crossref", kind: "warning" }))) return;
        await savePrefs();
      }
      doiRows = []; doiCounts = {}; doiReport = ""; doiCurrent = null;
      doiAction = { kind, live: cr.live };
      const scope = doiScope || null;
      const res = kind === "check"
        ? await invoke<{ counts: Record<string, number>; report: string }>("doi_check", { scope, kinds: doiKinds, searchTitles: doiSearch })
        : kind === "update"
        ? await invoke<{ counts: Record<string, number>; report: string }>("doi_update", { scope, limit: atMost(updLimit), live: cr.live })
        : await invoke<{ counts: Record<string, number>; report: string }>("doi_register", { scope, limit: atMost(doiLimit), live: cr.live, searchTitles: doiSearch });
      doiCounts = res.counts;
      doiReport = res.report;
    } catch (err) {
      doiMessage = fromError(err);
    } finally {
      doiRunning = false;
      // the rows say what became of each thesis
      if (doiMessage?.key === "stoppingDoi") doiMessage = null;
    }
  }

  async function logout() {
    try {
      await invoke("logout");
      account = null; scan = null; doiMessage = null;
    } catch (err) {
      message = fromError(err);
    }
  }

  async function saveReport() {
    const name = doiReport.split(/[\\/]/).pop() || "doi-report.csv";
    const dest = await save({ defaultPath: name, filters: [{ name: "CSV", extensions: ["csv"] }] });
    if (dest) {
      try { await invoke("doi_save_report", { dest }); } catch (err) { doiMessage = fromError(err); }
    }
  }

  // Keyboard shortcuts, only for things that cannot do harm: Ctrl+1/2/3 (⌘ on a Mac) for the
  // tabs, Ctrl+O to choose a folder, Esc to close a note. Start, Register and Stop have none.
  function shortcut(e: KeyboardEvent) {
    if (e.key === "Escape") { openInfo = null; return; }
    if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || consent === null) return;
    const tab = ({ "1": "login", "2": "upload", "3": "doi" } as const)[e.key as "1" | "2" | "3"];
    if (tab) {
      e.preventDefault();
      mode = tab;
    } else if (e.key.toLowerCase() === "o") {
      e.preventDefault();
      if (!account || running || startupOpts.folder) return;
      mode = "upload";
      pickFolder();
    }
  }

  async function pickFolder() {
    if (running || startupOpts.folder) return;
    const f = await open({ directory: true, multiple: false, defaultPath: folder || undefined });
    if (typeof f === "string") {
      folder = f;
      localStorage.setItem("folder", f);
      await rescan();
    }
  }

  async function rescan() {
    if (!account || !folder || !collection) { scan = null; return; }
    localStorage.setItem("collection", collection);
    try {
      scan = await invoke<Scan>("scan", { folder, collection, pdfOnly });
    } catch (err) {
      message = fromError(err);
    }
  }

  async function start() {
    if (running || updatePct !== null) return;
    running = true; message = null; log = []; current = null; resetSpeed();
    setPaused({ base, folder, collection, pdfOnly, at: new Date().toISOString(), status: "running" });
    // first, the whole repository: files whose item was moved to another collection (once
    // described) would otherwise be uploaded again as duplicates
    let skipElsewhere = true;
    message = { key: "checkingRepo" };
    try {
      const c = await invoke<{ todo: number; in_collection: number; elsewhere: number; examples: string[] }>("upload_check", { folder, collection, pdfOnly });
      message = null;
      if (c.elsewhere > 0) {
        skipElsewhere = await ask(t.elsewhereAsk(c.elsewhere, c.todo, c.examples.join(", ")),
                                  { title: "DSpace Upload", kind: "warning", okLabel: t.skipThem, cancelLabel: t.uploadAnyway });
      }
    } catch {
      // the check could not finish (e.g. the network): the upload checks the repository itself
      message = null;
    }
    try {
      await invoke("upload", { folder, collection, pdfOnly, skipElsewhere });
    } catch (err) {
      message = fromError(err);
      running = false;
    }
  }

  // each Stop stops its own run only: the upload, or the Check or Register
  async function stop() {
    await invoke("cancel", { run: "upload" });
    if (running) message = { key: "stopping" };
  }
  async function stopDoi() {
    await invoke("cancel", { run: "doi" });
    if (doiRunning) doiMessage = { key: "stoppingDoi" };
  }
</script>

{#snippet langMenu()}
  <select class="lang" aria-label="Language / Langue / Idioma / Lugha / اللغة" value={lang}
          onchange={(e) => setLang((e.currentTarget as HTMLSelectElement).value as Lang)}>
    {#each LANGS as l}<option value={l.code} lang={l.code}>{l.name}</option>{/each}
  </select>
{/snippet}

<svelte:window onclick={() => (openInfo = null)} onkeydown={shortcut} />

{#snippet info(text: string)}
  <span class="info">
    <span class="i" role="button" tabindex="0" aria-label={t.moreInfo} title={t.moreInfo} aria-expanded={openInfo === text}
      onclick={(e) => toggleInfo(e, text)}
      onkeydown={(e) => { if (e.key === "Enter" || e.key === " ") toggleInfo(e, text); }}>i</span>
    {#if openInfo === text}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions (the click only keeps the note from folding the section or focusing the field) -->
      <span class="bubble" role="note" onclick={(e) => { e.preventDefault(); e.stopPropagation(); }}>{text}</span>
    {/if}
  </span>
{/snippet}

<main>
  <div class="row between">
    <h1>DSpace Upload</h1>
    {@render langMenu()}
  </div>

  {#if consent === null}
  <div class="card consent">
    <h2>{t.consentTitle}</h2>
    <p>{t.consentLead}</p>
    <p class="hint">{t.telemetryHint}</p>
    <div class="row">
      <button class="primary" onclick={() => choose(true)}>{t.consentYes}</button>
      <button onclick={() => choose(false)}>{t.consentNo}</button>
    </div>
    <p class="hint">{t.consentNote}</p>
  </div>
  {:else}

  {#if update}
    <div class="update row between">
      <span>
        {#if updatePct !== null}{t.updating(updatePct)}
        {:else}{t.updateAvailable(update.version)}{#if running || doiRunning} {t.updateAfterRun}{/if}{/if}
        {#if updateError}<br /><span class="dim">{t.updateFailed} {updateError}</span>{/if}
      </span>
      <button class="primary" onclick={installUpdate} disabled={running || doiRunning || updatePct !== null}>{t.updateNow}</button>
    </div>
  {/if}

  <nav class="tabs">
    <button class:active={mode === "login"} onclick={() => (mode = "login")} title="Ctrl+1">{t.tabLogin}</button>
    <!-- an upload and a Check or Register can run at the same time; a dot on the tab of each
         run that is going -->
    <button class:active={mode === "upload"} class:going={running} onclick={() => (mode = "upload")} title="Ctrl+2">{t.tabUpload}</button>
    <button class:active={mode === "doi"} class:going={doiRunning} onclick={() => (mode = "doi")} title="Ctrl+3">{t.tabDoi}</button>
  </nav>
  {#if startupOpts.test}<p class="testbar">{t.testSession}</p>{/if}
  {#if startupOpts.error}<p class="warn"><span dir="auto">{t.startupError}</span> <bdi dir="ltr">{startupOpts.error}</bdi></p>{/if}

  {#if mode === "login"}
    <section class="card">
      {#if !account}
      <form class="grid" onsubmit={login}>
        <div class="field">
          <div class="row">
            <label for="repo">{t.repository}</label>
            <select class="pick" aria-label={t.pickDefault} disabled={busy} onchange={pickDefault}>
              <option value="">{t.pickDefault}</option>
              <option value="ub">{t.ub}</option>
              <option value="demo">{t.demo}</option>
            </select>
            {@render info(t.iRepository)}
          </div>
          <input id="repo" bind:value={base} placeholder="https://repository.example.org" required dir="ltr" />
        </div>
        <label>{t.email} <input bind:value={user} type="email" autocomplete="username" required dir="ltr" /></label>
        <label>{t.password} <input bind:value={password} type="password" autocomplete="current-password" required dir="ltr" /></label>
        <label class="check"><input type="checkbox" bind:checked={remember} /> {t.remember} {@render info(t.iRemember)}</label>
        <div class="row">
          <button type="submit" class="primary" disabled={busy}>{busy ? t.connecting : t.login}</button>
        </div>
        <p class="hint">{t.demoHint}</p>
      </form>
      {:else}
        <div class="row between">
          <span>{t.loggedInAs} <strong>{account.name}</strong> (<bdi dir="ltr">{account.email}</bdi>)</span>
          <button class="link" onclick={logout} disabled={running || doiRunning}>{t.logout}</button>
        </div>
      {/if}
    </section>
  {:else if !account}
    <section class="card">
      <p class="summary">{t.loginFirst}</p>
      <div class="row"><button class="primary" onclick={() => (mode = "login")}>{t.tabLogin}</button></div>
    </section>
  {:else if mode === "upload"}
    <p class="lead">{t.lead}</p>
    <section class="card">

      <label><span>{t.collection} {@render info(t.iCollection)}</span>
        <select bind:value={collection} onchange={rescan} disabled={running || account.collections.length === 0}>
          {#each account.collections as c}
            <option value={c.uuid}>{c.name}</option>
          {/each}
        </select>
      </label>

      <div class="row">
        <button onclick={pickFolder} disabled={running || !!startupOpts.folder} title="Ctrl+O">{t.chooseFolder}</button>
        {@render info(t.iFolder)}
        <span class="path" dir={folder ? "ltr" : undefined}>{folder || t.noFolder}</span>
        {#if startupOpts.folder}<span class="dim">{t.folderFixed}</span>{/if}
      </div>
      <label class="check"><input type="checkbox" bind:checked={pdfOnly} disabled={running}
        onchange={() => { localStorage.setItem("pdfOnly", pdfOnly ? "on" : "off"); rescan(); }} /> {t.pdfOnly} {@render info(t.iPdfOnly)}</label>

      {#if scan}
        <p class="summary">
          {t.inFolder(scan.total)} · {t.already(scan.done)} ·
          <strong>{t.toUpload(scan.todo.length)}</strong> ({mb(scan.bytes_todo)})
        </p>
      {/if}

      <div class="row">
        {#if !running}
          <button class="primary" onclick={start} disabled={!scan || scan.todo.length === 0 || !collection}>{paused ? t.resume : t.start}</button>
        {:else}
          <button class="pause" onclick={stop}>{t.pause}</button>
        {/if}
      </div>
      {#if paused && !message}
        {@const when = new Date(paused.at).toLocaleString(dateLocale(lang), { day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit", hourCycle: "h23" })}
        <p class="paused">{paused.status === "paused" ? t.pausedNote(when, scan?.todo.length ?? 0) : t.interruptedNote(when, scan?.todo.length ?? 0)}</p>
      {/if}
    </section>

    {#if current && (running || log.length)}
      <section class="card">
        <progress max={current.bytes_total || 1} value={current.bytes_done}></progress>
        <p class="summary">
          {#if running && current.status === "checking"}
            {t.checking}
          {:else if running && current.status === "second-pass"}
            {t.secondPass}
          {:else if running && current.status === "retrying"}
            {t.nOfM(current.index, current.total)} <bdi dir="ltr">{current.file}</bdi><br /><span class="warn">{t.retrying} {current.error}</span>
          {:else if running && current.status === "uploading"}
            {t.nOfM(current.index, current.total)} <bdi dir="ltr">{current.file}</bdi>
          {/if}
          <br />{t.uploadedN(uploaded)}{errors ? t.failedN(errors) : ""} · {t.bytesOf(mb(current.bytes_done), mb(current.bytes_total))}
          {#if running && speed && speed.bps > 0}
            <br />{speed.whole ? t.speedStart(rateText(speed.bps)) : t.speedWindow(rateText(speed.bps))}
            {#if current.bytes_total > current.bytes_done} · {etaText(current, speed.bps)}{/if}
          {/if}
        </p>
        <ul class="log">
          {#each log as p}
            <li class={p.status}>
              {#if p.status === "submitted"}✓ <bdi dir="ltr">{p.file}</bdi> → <bdi dir="ltr">{p.handle ?? t.noHandle}</bdi>{p.archived ? "" : ` (${t.awaiting})`} <span class="dim">{p.seconds} s</span>
              {:else if p.status === "repaired"}✓ <bdi dir="ltr">{p.file}</bdi> → <bdi dir="ltr">{p.handle ?? t.noHandle}</bdi> <span class="dim">({t.repaired}) {p.seconds} s</span>
              {:else if p.status === "exists"}= <bdi dir="ltr">{p.file}</bdi>{t.colon}<span class="dim">{t.exists}</span>
              {:else if p.status === "exists_elsewhere"}= <bdi dir="ltr">{p.file}</bdi>{t.colon}<span class="dim">{t.existsElsewhere}</span> {#if p.handle}<bdi dir="ltr" class="dim">{p.handle}</bdi>{/if}
              {:else if p.status === "changed"}≠ <bdi dir="ltr">{p.file}</bdi> → <bdi dir="ltr">{p.handle ?? t.noHandle}</bdi>{t.colon}<span class="warn">{t.changed}</span>
              {:else}✗ <bdi dir="ltr">{p.file}</bdi>{t.colon}{#if p.error?.includes("HTTP 413")}{t.tooLarge(fileSize(p.file))}{:else}<bdi dir="ltr">{p.error}</bdi>{/if}{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}
    {:else}
    <section class="card">
      <p class="hint">{t.doiLead}</p>
      <!-- always shown, not folded: people should see which system and prefix they are using -->
      <div class="crbox" class:live={cr.live}>
        <h3>{t.crSettings} {@render info(t.iCrSystem)}</h3>
        <div class="grid">
          <label class="check"><input type="radio" name="crsys" value={false} bind:group={cr.live} /> {t.crTest}</label>
          <label class="check"><input type="radio" name="crsys" value={true} bind:group={cr.live} disabled={startupOpts.test} /> <strong>{t.crLive}</strong></label>
          <label><span>{t.crPrefix} {@render info(t.iCrPrefix)}</span> <input bind:value={cr.prefix} placeholder="10.12345" dir="ltr" /></label>
          <label><span>{t.crStem} {@render info(t.iCrStem)}</span> <input bind:value={cr.stem} placeholder="dub" dir="ltr" /></label>
          <p class="hint">{t.crExample(String.fromCodePoint(0x2066) + crExampleDoi + String.fromCodePoint(0x2069))}</p>
          <label><span>{t.crUser} {@render info(t.iCrUser)}</span> <input bind:value={cr.user} autocomplete="off" dir="ltr" aria-invalid={crUserBad} /></label>
          {#if crUserBad}<p class="warn">{t.crUserBad}</p>{/if}
          <label>{t.crPassword} <input bind:value={cr.password} type="password" autocomplete="off" dir="ltr" /></label>
          <label><span>{t.crDepositor} {@render info(t.iCrDepositor)}</span> <input bind:value={cr.depositor_name} /></label>
          <label><span>{t.crEmail} {@render info(t.iCrEmail)}</span> <input bind:value={cr.email} type="email" dir="ltr" /></label>
          <label><span>{t.crInstitution} {@render info(t.iCrInstitution)}</span> <input bind:value={cr.institution} /></label>
          <div class="row"><button onclick={saveCrossref} disabled={doiRunning}>{t.save}</button>{#if crSaved}<span class="dim">{t.saved}</span>{/if}</div>
        </div>
      </div>

      <label><span>{t.scope} {@render info(t.iScope)}</span>
        <select bind:value={doiScope} disabled={doiRunning}>
          <option value="">{t.wholeRepo}</option>
          {#each account.collections as c}<option value={c.uuid}>{c.name}</option>{/each}
        </select>
      </label>
      <label><span>{t.kinds} {@render info(t.iKinds)}</span>
        <select bind:value={doiKinds} disabled={doiRunning}>
          <option value="all">{t.kAll}</option>
          <option value="articles">{t.kArticles}</option>
          <option value="theses">{t.kTheses}</option>
        </select>
      </label>
      <label class="check"><input type="checkbox" bind:checked={doiSearch} disabled={doiRunning} /> {t.searchTitles} {@render info(t.iSearchTitles)}</label>
      {#if !doiRunning}
        <div class="row wrap">
          <button onclick={() => doiRun("check")}>{t.check}</button>
          <span class="dim">{t.checkNote}</span> {@render info(t.iCheck)}
        </div>
        <div class="row wrap">
          <button class={cr.live ? "danger" : "primary"} onclick={() => doiRun("register")}>{t.register}</button>
          <label class="check">{t.regLimit} <input class="num" type="number" min="1" max="1000" bind:value={doiLimit} /> {@render info(t.iRegLimit)}</label>
        </div>
        <div class="row wrap">
          <button class={cr.live ? "danger" : "primary"} onclick={() => doiRun("update")}>{t.update}</button>
          <label class="check">{t.updLimit} <input class="num" type="number" min="1" max="1000" bind:value={updLimit} /> {@render info(t.iUpdate)}</label>
        </div>
        <p class={cr.live ? "warn" : "hint"}>{cr.live ? t.crLive : t.crTest}</p>
      {:else}
        <div class="row"><button class="danger" onclick={stopDoi}>{t.stop}</button></div>
      {/if}
    </section>

    {#if doiCurrent || doiRows.length}
      <section class="card">
        {#if doiAction}
          <p class={doiAction.kind !== "check" && doiAction.live ? "warn" : "summary"}><strong>
            {#if doiAction.kind === "check"}{t.checkNote}
            {:else}{doiAction.kind === "update" ? t.updateOn : t.registerOn} {doiAction.live ? "doi.crossref.org" : "test.crossref.org"}{t.colon}{doiAction.live ? t.crLive : t.crTest}{/if}
          </strong></p>
        {/if}
        {#if doiRunning && doiCurrent}
          <p class="summary">
            {#if doiCurrent.status === "depositing"}{t.depositing}
            {:else if doiCurrent.status === "waiting"}{t.waitingCr}
            {:else if doiCurrent.total}{t.itemNofM(doiCurrent.index, doiCurrent.total)} <bdi>{doiCurrent.title}</bdi>{/if}
          </p>
        {/if}
        <p class="summary">
          {#each Object.entries(doiCounts).filter(([, n]) => n > 0) as [st, n]}<span class="chip {st}">{stLabel(st)}{t.colon}{n}</span> {/each}
        </p>
        {#if doiReport && !doiRunning}<div class="row"><button onclick={saveReport}>{t.saveReport}</button></div>{/if}
        <ul class="log">
          {#each doiRows as r}
            <li class={["failed", "lookup_failed", "doi_not_registered", "doi_conflict"].includes(r.status) ? "error" : ""}>
              <bdi dir="ltr">{r.handle}</bdi> <span class="dim">({t.kindNames[r.kind] ?? r.kind})</span> <bdi>{r.title}</bdi>{t.colon}
              <strong>{stLabel(r.status)}</strong>
              {#if r.doi}
                {#if r.status === "test_ok" || r.status === "ready" || r.status === "pending"}<bdi dir="ltr">{r.doi}</bdi>
                {:else}<a href={"https://doi.org/" + r.doi} dir="ltr" onclick={(e) => { e.preventDefault(); openUrl("https://doi.org/" + r.doi).catch(() => {}); }}>{r.doi}</a>{/if}
              {/if}
              {#if r.found && r.status !== "has_doi"}<span class="dim">({r.found.type}{r.found.container ? ", " + r.found.container : ""}{r.found.year ? ", " + r.found.year : ""})</span>{/if}
              {#if r.detail}<span class="dim"><bdi dir="ltr">{r.detail}</bdi></span>{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {/if}

  {#if shown}
    <p class="message">
      {#if shown.key}{t[shown.key]}{/if}
      {#if shown.key && shown.raw}<br /><span class="dim">{t.details}{t.colon}{shown.raw}</span>
      {:else if shown.raw}{shown.raw}{/if}
    </p>
  {/if}

  {#if appVersion}
    <p class="footer">
      DSpace Upload · {t.version} {appVersion} ·
      <button class="link small" onclick={checkForUpdates} disabled={checkState === "checking"}>
        {checkState === "checking" ? t.checkingUpdates : t.checkUpdates}
      </button> ·
      <a href={REPO} onclick={(e) => { e.preventDefault(); openUrl(REPO).catch(() => {}); }}>GitHub</a>
      {#if checkState === "latest"}<br />{t.upToDate}
      {:else if checkState && checkState !== "checking"}<br />{t.checkFailed} {checkState}{/if}
    </p>
  {/if}
  <p class="footer">
    <label class="check"><input type="checkbox" bind:checked={telemetry} /> {t.telemetry}</label>
    <br />{t.telemetryHint}
  </p>
  {/if}
</main>

<style>
  :global(body) {
    margin: 0;
    font-family: Ubuntu, system-ui, -apple-system, "Segoe UI", sans-serif;
    font-size: 15px;
    color: #1d2330;
    background: #f4f5f7;
  }
  main { max-width: 720px; margin: 0 auto; padding: 24px; }
  h1 { font-size: 22px; margin: 0 0 4px; }
  .lead { color: #555c6b; margin: 0 0 18px; }
  .card { background: #fff; border: 1px solid #dde1e7; border-radius: 8px; padding: 16px; margin-bottom: 16px; display: grid; gap: 12px; }
  label { display: grid; gap: 4px; font-weight: 500; }
  input, select { font: inherit; padding: 7px 9px; border: 1px solid #c8ced8; border-radius: 6px; }
  button { font: inherit; padding: 7px 14px; border-radius: 6px; border: 1px solid #c8ced8; background: #fff; cursor: pointer; }
  button:disabled { opacity: 0.5; cursor: default; }
  button.primary { background: #1f5fbf; border-color: #1f5fbf; color: #fff; }
  button.danger { background: #b3261e; border-color: #b3261e; color: #fff; }
  button.link { border: none; background: none; color: #1f5fbf; padding: 0; }
  .hint { margin: 0; font-size: 13px; color: #6b7280; }
  .lang { font-size: 13px; padding: 3px 8px; }
  :global(html[dir="rtl"] body) { font-family: Ubuntu, "Noto Sans Arabic", "Segoe UI", Tahoma, sans-serif; }
  .row { display: flex; gap: 10px; align-items: center; }
  .between { justify-content: space-between; }
  .path { font-family: ui-monospace, monospace; font-size: 13px; color: #555c6b; word-break: break-all; }
  .summary { margin: 0; }
  progress { width: 100%; height: 14px; }
  .log { list-style: none; margin: 0; padding: 0; max-height: 280px; overflow: auto; font-size: 13px; }
  .log li { padding: 2px 0; }
  .log li.error { color: #b3261e; }
  .dim { color: #8a90a0; }
  .warn { color: #a15c00; font-size: 13px; }
  .update { background: #e8f0fd; border: 1px solid #b6cdf4; border-radius: 8px; padding: 10px 14px; margin-bottom: 16px; }
  .footer { color: #8a90a0; font-size: 12px; text-align: center; margin-top: 8px; }
  button.small { font-size: 12px; }
  .footer a { color: #1f5fbf; text-decoration: none; }
  .consent h2 { font-size: 18px; margin: 0; }
  .consent p { margin: 0; }
  .field { display: grid; gap: 4px; }
  .field label { font-weight: 500; }
  select.pick { font-size: 13px; padding: 3px 6px; }
  .tabs button.going::after { content: " ●"; color: #2e9b4f; }
  .tabs button.active.going::after { color: #b9f2c9; }
  .tabs { display: flex; gap: 6px; margin-bottom: 12px; flex-wrap: wrap; }
  .tabs button.active { background: #1f5fbf; border-color: #1f5fbf; color: #fff; }
  .grid { display: grid; gap: 10px; margin-top: 10px; }
  .crbox { border: 1px solid #c8d6ef; border-left: 5px solid #1f5fbf; border-radius: 6px; padding: 10px 14px; background: #f7f9fd; }
  .crbox.live { border-color: #e6b4b0; border-left-color: #b3261e; background: #fdf6f5; }
  .crbox h3 { font-size: 15px; margin: 0; }
  .wrap { flex-wrap: wrap; }
  input.num { width: 5em; }
  .chip { display: inline-block; background: #eef0f3; border-radius: 10px; padding: 1px 8px; margin: 2px 2px 2px 0; font-size: 13px; }
  .chip.registered, .chip.updated, .chip.test_ok, .chip.ready { background: #e3f4e8; }
  .chip.outdated { background: #fff3d6; }
  .chip.failed, .chip.lookup_failed, .chip.doi_not_registered, .chip.doi_conflict { background: #fde7e5; }
  .chip.match, .chip.possible { background: #fff3d6; }
  .check { display: inline-flex; gap: 6px; align-items: center; font-weight: normal; }
  .check input { margin: 0; }
  .info { position: relative; display: inline-block; vertical-align: middle; }
  .info .i { display: inline-flex; align-items: center; justify-content: center; width: 16px; height: 16px; border: 1.5px solid #1f5fbf; border-radius: 50%;
    color: #1f5fbf; font: italic 600 11px/1 Georgia, "Times New Roman", serif; cursor: pointer; user-select: none; }
  .info .i:hover, .info .i:focus-visible, .info .i[aria-expanded="true"] { background: #1f5fbf; color: #fff; outline: none; }
  .info .bubble { position: absolute; top: 22px; inset-inline-start: -8px; z-index: 10; width: min(340px, 80vw); padding: 8px 10px;
    background: #1d2330; color: #fff; border-radius: 6px; font-size: 13px; font-weight: normal; line-height: 1.4; white-space: normal;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.18); cursor: auto; }
  input[aria-invalid="true"] { border-color: #a15c00; }
  .paused { background: #eef4ff; border: 1px solid #b9cdf0; padding: 8px 12px; border-radius: 6px; margin: 0; }
  button.pause { background: #fff; border-color: #c08a00; color: #8a5a00; font-weight: 600; }
  .message { background: #fff7e0; border: 1px solid #ecd48a; padding: 10px 12px; border-radius: 6px; }
  .testbar {
    background: #fff3cd;
    color: #5c4400;
    border: 1px solid #e0c060;
    border-radius: 4px;
    padding: 0.3rem 0.6rem;
    font-size: 0.9rem;
  }
</style>
