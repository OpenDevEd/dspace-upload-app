<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { open } from "@tauri-apps/plugin-dialog";
  import { check, type Update } from "@tauri-apps/plugin-updater";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { getVersion } from "@tauri-apps/api/app";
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
      lead: "Uploads every file in a folder to a DSpace collection. Each item gets the file name as its title and the file's modification time as its description. For a PDF, the year and the faculty typed into its document properties (Subject and Keywords) are kept as well. If the collection's form requires a date and a type, they are set to 2211 and \"Other\" as placeholders, to be corrected later.",
      repository: "Repository", email: "Email", password: "Password",
      login: "Log in", connecting: "Connecting…", quick: "Fill in default settings:", ub: "Université du Burundi", demo: "Use demo server",
      demoHint: "The demo server (demo.dspace.org) is public and reset regularly: try it with dummy files only, never real documents.",
      loggedInAs: "Logged in as", logout: "Log out", collection: "Collection",
      chooseFolder: "Choose folder…", noFolder: "No folder chosen",
      inFolder: (n: number) => `${n} files in the folder`, already: (n: number) => `${n} already uploaded`,
      toUpload: (n: number) => `${n} to upload`,
      start: "Start upload", stop: "Stop",
      nOfM: (i: number, n: number) => `${i} of ${n}:`,
      uploadedN: (n: number) => `${n} uploaded`, failedN: (n: number) => `, ${n} failed`,
      bytesOf: (a: string, b: string) => `${a} of ${b}`, noHandle: "(no handle)",
      noCollections: "Logged in, but this account cannot submit to any collection. Ask the repository administrator for submit (or collection-admin) rights.",
      checking: "Checking what is already in the collection…", exists: "already in the collection", awaiting: "awaiting review",
      retrying: "Temporary problem, retrying:", repaired: "file added to the existing item",
      secondPass: "Trying the failed files once more in a minute…",
      finished: "Finished.", stopped: "Stopped. Start again to continue where it left off.",
      stopping: "Stopping after the current file…",
      loginFailed: "Login failed: check the email address and password.",
      connectFailed: "Could not reach the repository: check the address and the internet connection.",
      details: "Details",
      updateAvailable: (v: string) => `Version ${v} is available.`, updateNow: "Update now",
      updating: (pct: number) => `Downloading the update… ${pct}%`, updateAfterRun: "You can update when the upload has finished.",
      updateFailed: "The update could not be installed:", version: "Version",
      checkUpdates: "Check for updates", checkingUpdates: "Checking…", upToDate: "You have the latest version.",
      checkFailed: "Could not check for updates:",
      telemetry: "Enable telemetry",
      telemetryHint: "Sends usage data to the app's developers (Open Development and Education): logins (server and email, never the password), file names, titles, PDF properties, upload success and upload failure. Never the files themselves.",
      consentTitle: "Help improve DSpace Upload and let us support you if needed",
      consentLead: "May the app send usage data? This helps us see whether uploads work, and fix problems sooner.",
      consentYes: "Yes, send usage data", consentNo: "No, thanks",
      consentNote: "You can change this at any time with the box at the bottom of the window.",
    },
    fr: {
      lead: `Téléverse chaque fichier d’un dossier dans une collection DSpace. Chaque élément reçoit le nom du fichier comme titre et la date de modification du fichier comme description. Pour un PDF, l’année et la faculté saisies dans ses propriétés (Sujet et Mots-clés) sont aussi conservées. Si le formulaire de la collection exige une date et un type, ils sont fixés à 2211 et «${NB}Other${NB}» comme valeurs provisoires, à corriger plus tard.`,
      repository: "Dépôt", email: "Adresse e-mail", password: "Mot de passe",
      login: "Se connecter", connecting: "Connexion…", quick: `Remplir les réglages par défaut${NB}:`, ub: "Université du Burundi", demo: "Serveur de démonstration",
      demoHint: `Le serveur de démonstration (demo.dspace.org) est public et réinitialisé régulièrement${NB}: essayez-le uniquement avec des fichiers fictifs, jamais avec de vrais documents.`,
      loggedInAs: "Connecté en tant que", logout: "Se déconnecter", collection: "Collection",
      chooseFolder: "Choisir un dossier…", noFolder: "Aucun dossier choisi",
      inFolder: (n: number) => `${n} fichiers dans le dossier`, already: (n: number) => `${n} déjà téléversés`,
      toUpload: (n: number) => `${n} à téléverser`,
      start: "Démarrer le téléversement", stop: "Arrêter",
      nOfM: (i: number, n: number) => `${i} sur ${n}${NB}:`,
      uploadedN: (n: number) => `${n} téléversés`, failedN: (n: number) => `, ${n} en échec`,
      bytesOf: (a: string, b: string) => `${a} sur ${b}`, noHandle: "(pas de handle)",
      noCollections: "Connecté, mais ce compte ne peut déposer dans aucune collection. Demandez à l’administrateur du dépôt les droits de dépôt (ou d’administrateur de collection).",
      checking: "Vérification de ce qui se trouve déjà dans la collection…", exists: "déjà dans la collection", awaiting: "en attente de validation",
      retrying: `Problème temporaire, nouvel essai${NB}:`, repaired: "fichier ajouté à l’élément existant",
      secondPass: "Nouvel essai des fichiers en échec dans une minute…",
      finished: "Terminé.", stopped: "Arrêté. Relancez pour reprendre là où le téléversement s’est arrêté.",
      stopping: "Arrêt après le fichier en cours…",
      loginFailed: "Échec de la connexion : vérifiez l’adresse e-mail et le mot de passe.".replace(" :", NB + ":"),
      connectFailed: `Dépôt injoignable${NB}: vérifiez l’adresse et la connexion internet.`,
      details: "Détails",
      updateAvailable: (v: string) => `La version ${v} est disponible.`, updateNow: "Mettre à jour",
      updating: (pct: number) => `Téléchargement de la mise à jour… ${pct}${NB}%`, updateAfterRun: "Vous pourrez mettre à jour à la fin du téléversement.",
      updateFailed: `La mise à jour n’a pas pu être installée${NB}:`, version: "Version",
      checkUpdates: "Rechercher des mises à jour", checkingUpdates: "Recherche…", upToDate: "Vous avez la dernière version.",
      checkFailed: `Impossible de rechercher des mises à jour${NB}:`,
      telemetry: "Activer la télémétrie",
      telemetryHint: "Envoie des données d’utilisation aux développeurs de l’application (Open Development and Education) : connexions (serveur et e-mail, jamais le mot de passe), noms de fichiers, titres, propriétés des PDF, envois réussis et envois échoués. Jamais les fichiers eux-mêmes.",
      consentTitle: "Aidez à améliorer DSpace Upload et permettez-nous de vous aider si besoin",
      consentLead: "L’application peut-elle envoyer des données d’utilisation ? Cela nous aide à vérifier que les envois fonctionnent et à corriger les problèmes plus vite.",
      consentYes: "Oui, envoyer les données d’utilisation", consentNo: "Non, merci",
      consentNote: "Vous pouvez modifier ce choix à tout moment avec la case en bas de la fenêtre.",
    },
    es: {
      lead: "Sube todos los archivos de una carpeta a una colección de DSpace. Cada ítem recibe el nombre del archivo como título y la fecha de modificación del archivo como descripción. En un PDF, también se conservan el año y la facultad escritos en sus propiedades (Asunto y Palabras clave). Si el formulario de la colección exige una fecha y un tipo, se rellenan provisionalmente con 2211 y «Other», para corregirlos más adelante.",
      repository: "Repositorio", email: "Correo electrónico", password: "Contraseña",
      login: "Iniciar sesión", connecting: "Conectando…", quick: "Rellenar la configuración predeterminada:", ub: "Université du Burundi", demo: "Servidor de demostración",
      demoHint: "El servidor de demostración (demo.dspace.org) es público y se reinicia con regularidad: pruébelo solo con archivos de prueba, nunca con documentos reales.",
      loggedInAs: "Sesión iniciada como", logout: "Cerrar sesión", collection: "Colección",
      chooseFolder: "Elegir carpeta…", noFolder: "Ninguna carpeta elegida",
      inFolder: (n: number) => `${n} archivos en la carpeta`, already: (n: number) => `${n} ya subidos`,
      toUpload: (n: number) => `${n} por subir`,
      start: "Iniciar la subida", stop: "Detener",
      nOfM: (i: number, n: number) => `${i} de ${n}:`,
      uploadedN: (n: number) => `${n} subidos`, failedN: (n: number) => `, ${n} con error`,
      bytesOf: (a: string, b: string) => `${a} de ${b}`, noHandle: "(sin handle)",
      noCollections: "Sesión iniciada, pero esta cuenta no puede depositar en ninguna colección. Pida al administrador del repositorio permisos de depósito (o de administrador de colección).",
      checking: "Comprobando lo que ya está en la colección…", exists: "ya está en la colección", awaiting: "pendiente de revisión",
      retrying: "Problema temporal, reintentando:", repaired: "archivo añadido al ítem existente",
      secondPass: "Se volverán a intentar los archivos con error dentro de un minuto…",
      finished: "Terminado.", stopped: "Detenido. Vuelva a iniciar para continuar donde se quedó.",
      stopping: "Deteniendo después del archivo actual…",
      loginFailed: "Error al iniciar sesión: compruebe el correo electrónico y la contraseña.",
      connectFailed: "No se pudo acceder al repositorio: compruebe la dirección y la conexión a internet.",
      details: "Detalles",
      updateAvailable: (v: string) => `La versión ${v} está disponible.`, updateNow: "Actualizar ahora",
      updating: (pct: number) => `Descargando la actualización… ${pct} %`, updateAfterRun: "Podrá actualizar cuando termine la subida.",
      updateFailed: "No se pudo instalar la actualización:", version: "Versión",
      checkUpdates: "Buscar actualizaciones", checkingUpdates: "Buscando…", upToDate: "Tiene la versión más reciente.",
      checkFailed: "No se pudieron buscar actualizaciones:",
      telemetry: "Activar la telemetría",
      telemetryHint: "Envía datos de uso a los desarrolladores de la aplicación (Open Development and Education): inicios de sesión (servidor y correo, nunca la contraseña), nombres de archivo, títulos, propiedades de los PDF, subidas correctas y subidas fallidas. Nunca los archivos.",
      consentTitle: "Ayude a mejorar DSpace Upload y permítanos ayudarle si lo necesita",
      consentLead: "¿Puede la aplicación enviar datos de uso? Así podemos comprobar que las subidas funcionan y corregir los problemas antes.",
      consentYes: "Sí, enviar datos de uso", consentNo: "No, gracias",
      consentNote: "Puede cambiarlo en cualquier momento con la casilla de la parte inferior de la ventana.",
    },
    pt: {
      lead: "Envia todos os ficheiros de uma pasta para uma coleção DSpace. Cada item recebe o nome do ficheiro como título e a data de modificação do ficheiro como descrição. Num PDF, o ano e a faculdade escritos nas suas propriedades (Assunto e Palavras-chave) também são mantidos. Se o formulário da coleção exigir uma data e um tipo, são preenchidos provisoriamente com 2211 e «Other», a corrigir mais tarde.",
      repository: "Repositório", email: "E-mail", password: "Palavra-passe",
      login: "Iniciar sessão", connecting: "A ligar…", quick: "Preencher as definições predefinidas:", ub: "Université du Burundi", demo: "Servidor de demonstração",
      demoHint: "O servidor de demonstração (demo.dspace.org) é público e reposto regularmente: experimente-o apenas com ficheiros fictícios, nunca com documentos reais.",
      loggedInAs: "Sessão iniciada como", logout: "Terminar sessão", collection: "Coleção",
      chooseFolder: "Escolher pasta…", noFolder: "Nenhuma pasta escolhida",
      inFolder: (n: number) => `${n} ficheiros na pasta`, already: (n: number) => `${n} já enviados`,
      toUpload: (n: number) => `${n} por enviar`,
      start: "Iniciar o envio", stop: "Parar",
      nOfM: (i: number, n: number) => `${i} de ${n}:`,
      uploadedN: (n: number) => `${n} enviados`, failedN: (n: number) => `, ${n} com erro`,
      bytesOf: (a: string, b: string) => `${a} de ${b}`, noHandle: "(sem handle)",
      noCollections: "Sessão iniciada, mas esta conta não pode depositar em nenhuma coleção. Peça ao administrador do repositório permissões de depósito (ou de administrador de coleção).",
      checking: "A verificar o que já está na coleção…", exists: "já está na coleção", awaiting: "a aguardar revisão",
      retrying: "Problema temporário, nova tentativa:", repaired: "ficheiro adicionado ao item existente",
      secondPass: "Nova tentativa dos ficheiros com erro dentro de um minuto…",
      finished: "Concluído.", stopped: "Parado. Volte a iniciar para continuar onde parou.",
      stopping: "A parar depois do ficheiro atual…",
      loginFailed: "Falha ao iniciar sessão: verifique o e-mail e a palavra-passe.",
      connectFailed: "Não foi possível aceder ao repositório: verifique o endereço e a ligação à internet.",
      details: "Detalhes",
      updateAvailable: (v: string) => `A versão ${v} está disponível.`, updateNow: "Atualizar agora",
      updating: (pct: number) => `A transferir a atualização… ${pct} %`, updateAfterRun: "Poderá atualizar quando o envio terminar.",
      updateFailed: "Não foi possível instalar a atualização:", version: "Versão",
      checkUpdates: "Procurar atualizações", checkingUpdates: "A procurar…", upToDate: "Tem a versão mais recente.",
      checkFailed: "Não foi possível procurar atualizações:",
      telemetry: "Ativar a telemetria",
      telemetryHint: "Envia dados de utilização aos programadores da aplicação (Open Development and Education): inícios de sessão (servidor e e-mail, nunca a palavra-passe), nomes de ficheiros, títulos, propriedades dos PDF, envios bem-sucedidos e envios falhados. Nunca os próprios ficheiros.",
      consentTitle: "Ajude a melhorar o DSpace Upload e permita-nos apoiá-lo, se necessário",
      consentLead: "A aplicação pode enviar dados de utilização? Isso ajuda-nos a verificar se os envios funcionam e a corrigir problemas mais cedo.",
      consentYes: "Sim, enviar dados de utilização", consentNo: "Não, obrigado",
      consentNote: "Pode alterar esta opção a qualquer momento na caixa no fundo da janela.",
    },
    sw: {
      lead: "Hupakia kila faili lililo kwenye folda kwenye mkusanyiko wa DSpace. Kila kipengele hupewa jina la faili kama kichwa na tarehe ya mwisho faili lilipobadilishwa kama maelezo. Kwa PDF, mwaka na kitivo vilivyoandikwa kwenye sifa zake (Subject na Keywords) huhifadhiwa pia. Ikiwa fomu ya mkusanyiko inahitaji tarehe na aina, zinajazwa kwa muda kama 2211 na \"Other\", ili zirekebishwe baadaye.",
      repository: "Hazina", email: "Barua pepe", password: "Nenosiri",
      login: "Ingia", connecting: "Inaunganisha…", quick: "Jaza mipangilio chaguo-msingi:", ub: "Université du Burundi", demo: "Seva ya majaribio",
      demoHint: "Seva ya majaribio (demo.dspace.org) ni ya umma na huwekwa upya mara kwa mara: ijaribu kwa faili za majaribio tu, kamwe si nyaraka halisi.",
      loggedInAs: "Umeingia kama", logout: "Toka", collection: "Mkusanyiko",
      chooseFolder: "Chagua folda…", noFolder: "Hakuna folda iliyochaguliwa",
      inFolder: (n: number) => `Faili ${n} kwenye folda`, already: (n: number) => `${n} tayari zimepakiwa`,
      toUpload: (n: number) => `${n} za kupakia`,
      start: "Anza kupakia", stop: "Simamisha",
      nOfM: (i: number, n: number) => `${i} kati ya ${n}:`,
      uploadedN: (n: number) => `${n} zimepakiwa`, failedN: (n: number) => `, ${n} zimeshindwa`,
      bytesOf: (a: string, b: string) => `${a} kati ya ${b}`, noHandle: "(hakuna handle)",
      noCollections: "Umeingia, lakini akaunti hii haiwezi kuweka kwenye mkusanyiko wowote. Muombe msimamizi wa hazina ruhusa ya kuweka (au ya msimamizi wa mkusanyiko).",
      checking: "Inakagua kilichopo tayari kwenye mkusanyiko…", exists: "tayari kipo kwenye mkusanyiko", awaiting: "kinasubiri kukaguliwa",
      retrying: "Tatizo la muda, inajaribu tena:", repaired: "faili limeongezwa kwenye kipengele kilichopo",
      secondPass: "Itajaribu tena faili zilizoshindwa baada ya dakika moja…",
      finished: "Imekamilika.", stopped: "Imesimamishwa. Anza tena ili kuendelea ulipoishia.",
      stopping: "Inasimama baada ya faili la sasa…",
      loginFailed: "Kuingia kumeshindwa: hakiki barua pepe na nenosiri.",
      connectFailed: "Haiwezi kufikia hazina: hakiki anwani na muunganisho wa intaneti.",
      details: "Maelezo",
      updateAvailable: (v: string) => `Toleo ${v} linapatikana.`, updateNow: "Sasisha sasa",
      updating: (pct: number) => `Inapakua sasisho… ${pct}%`, updateAfterRun: "Unaweza kusasisha upakiaji utakapokamilika.",
      updateFailed: "Sasisho halikuweza kusakinishwa:", version: "Toleo",
      checkUpdates: "Angalia masasisho", checkingUpdates: "Inaangalia…", upToDate: "Una toleo jipya zaidi.",
      checkFailed: "Haikuweza kuangalia masasisho:",
      telemetry: "Washa telemetria",
      telemetryHint: "Hutuma data ya matumizi kwa watengenezaji wa programu (Open Development and Education): kuingia (seva na barua pepe, kamwe si nenosiri), majina ya faili, vichwa, sifa za PDF, upakiaji uliofanikiwa na upakiaji ulioshindwa. Kamwe si faili zenyewe.",
      consentTitle: "Saidia kuboresha DSpace Upload na uturuhusu kukusaidia inapohitajika",
      consentLead: "Je, programu inaweza kutuma data ya matumizi? Hii inatusaidia kuona kama upakiaji unafanya kazi, na kurekebisha matatizo mapema.",
      consentYes: "Ndiyo, tuma data ya matumizi", consentNo: "Hapana, asante",
      consentNote: "Unaweza kubadilisha hili wakati wowote kwa kisanduku kilicho chini ya dirisha.",
    },
    ar: {
      lead: "يرفع كل ملفات مجلد إلى مجموعة في DSpace. يأخذ كل عنصر اسم الملف عنوانًا له، وتاريخ آخر تعديل للملف وصفًا له. وفي ملفات PDF، يُحتفظ أيضًا بالسنة والكلية المكتوبتين في خصائص الملف (الموضوع والكلمات المفتاحية). إذا تطلّب نموذج المجموعة تاريخًا ونوعًا، يُملآن مؤقتًا بالقيمتين 2211 و\"Other\" لتصحيحهما لاحقًا.",
      repository: "المستودع", email: "البريد الإلكتروني", password: "كلمة المرور",
      login: "تسجيل الدخول", connecting: "جارٍ الاتصال…", quick: "ملء الإعدادات الافتراضية:", ub: "Université du Burundi", demo: "خادم العرض التجريبي",
      demoHint: "خادم العرض التجريبي (demo.dspace.org) عام ويُعاد ضبطه بانتظام: جرّبه بملفات تجريبية فقط، ولا تستخدم أبدًا وثائق حقيقية.",
      loggedInAs: "تم تسجيل الدخول باسم", logout: "تسجيل الخروج", collection: "المجموعة",
      chooseFolder: "اختيار مجلد…", noFolder: "لم يُختر أي مجلد",
      inFolder: (n: number) => `${n} ملفات في المجلد`, already: (n: number) => `${n} مرفوعة مسبقًا`,
      toUpload: (n: number) => `${n} للرفع`,
      start: "بدء الرفع", stop: "إيقاف",
      nOfM: (i: number, n: number) => `${i} من ${n}:`,
      uploadedN: (n: number) => `${n} مرفوعة`, failedN: (n: number) => `، ${n} فشلت`,
      bytesOf: (a: string, b: string) => `${a} من ${b}`, noHandle: "(بلا معرّف handle)",
      noCollections: "تم تسجيل الدخول، لكن هذا الحساب لا يستطيع الإيداع في أي مجموعة. اطلب من مسؤول المستودع صلاحيات الإيداع (أو صلاحيات مسؤول المجموعة).",
      checking: "جارٍ التحقق مما هو موجود في المجموعة…", exists: "موجود مسبقًا في المجموعة", awaiting: "بانتظار المراجعة",
      retrying: "مشكلة مؤقتة، جارٍ إعادة المحاولة:", repaired: "أُضيف الملف إلى العنصر الموجود",
      secondPass: "ستُعاد محاولة الملفات الفاشلة بعد دقيقة…",
      finished: "انتهى.", stopped: "توقّف. ابدأ من جديد للمتابعة من حيث توقّف.",
      stopping: "جارٍ الإيقاف بعد الملف الحالي…",
      loginFailed: "فشل تسجيل الدخول: تحقّق من البريد الإلكتروني وكلمة المرور.",
      connectFailed: "تعذّر الوصول إلى المستودع: تحقّق من العنوان ومن الاتصال بالإنترنت.",
      details: "التفاصيل",
      updateAvailable: (v: string) => `الإصدار ${v} متاح.`, updateNow: "التحديث الآن",
      updating: (pct: number) => `جارٍ تنزيل التحديث… ${pct}%`, updateAfterRun: "يمكنك التحديث عند انتهاء الرفع.",
      updateFailed: "تعذّر تثبيت التحديث:", version: "الإصدار",
      checkUpdates: "البحث عن تحديثات", checkingUpdates: "جارٍ البحث…", upToDate: "لديك أحدث إصدار.",
      checkFailed: "تعذّر البحث عن تحديثات:",
      telemetry: "تفعيل القياس عن بُعد",
      telemetryHint: "يرسل بيانات الاستخدام إلى مطوّري التطبيق (Open Development and Education): عمليات تسجيل الدخول (الخادم والبريد الإلكتروني، وليس كلمة المرور أبدًا)، وأسماء الملفات، والعناوين، وخصائص ملفات PDF، ونجاح الرفع وفشله. وليس الملفات نفسها أبدًا.",
      consentTitle: "ساعدنا في تحسين DSpace Upload واسمح لنا بدعمك عند الحاجة",
      consentLead: "هل يمكن للتطبيق إرسال بيانات الاستخدام؟ يساعدنا ذلك على التحقق من أن عمليات الرفع تعمل، وعلى إصلاح المشكلات بسرعة أكبر.",
      consentYes: "نعم، أرسل بيانات الاستخدام", consentNo: "لا، شكرًا",
      consentNote: "يمكنك تغيير ذلك في أي وقت من خلال المربع أسفل النافذة.",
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
  function setLang(l: Lang) { lang = l; localStorage.setItem("lang", l); }
  $effect(() => {
    document.documentElement.lang = lang;
    document.documentElement.dir = RTL.includes(lang) ? "rtl" : "ltr";
  });

  // a message is a key (shown in the current language) and/or raw text from the server
  type Msg = { key?: Key; raw?: string };
  let message = $state<Msg | null>(null);
  function fromError(err: unknown): Msg {
    const raw = String(err);
    if (raw.startsWith("login failed")) return { key: "loginFailed" };
    if (raw.startsWith("connect:")) return { key: "connectFailed", raw };
    return { raw };
  }

  // remembered between runs (never the password)
  let base = $state(localStorage.getItem("base") ?? "https://repository.ub.edu.bi");
  let user = $state(localStorage.getItem("user") ?? "");
  let password = $state("");
  let account = $state<Account | null>(null);
  let collection = $state(localStorage.getItem("collection") ?? "");
  let folder = $state(localStorage.getItem("folder") ?? "");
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
  // a file that failed in the first pass and worked in the second counts as uploaded, not failed
  let errors = $derived(log.filter((p) => p.status === "error" && !log.some((q) => q.file === p.file && q !== p && q.status !== "error")).length);
  let uploaded = $derived(log.filter((p) => p.status === "submitted" || p.status === "repaired").length);

  const mb = (b: number) => (b / 1e6).toFixed(1) + " MB";

  // updates: checked at start; installing restarts the app, so not during an upload
  let update = $state<Update | null>(null);
  let updatePct = $state<number | null>(null);
  let updateError = $state("");
  let appVersion = $state("");
  const REPO = "https://github.com/OpenDevEd/dspace-upload-app";
  // by hand: null = not asked, "checking", "latest", or an error text
  let checkState = $state<string | null>(null);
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
    if (!update || running) return;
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
    getVersion().then((v) => (appVersion = v)).catch(() => {});
    check().then((u) => (update = u)).catch(() => {}); // offline or no release yet: say nothing
    const un = listen<Progress>("progress", (e) => {
      const p = e.payload;
      current = p;
      if (["submitted", "repaired", "error", "exists"].includes(p.status)) log = [p, ...log].slice(0, 500);
      if (p.status === "finished" || p.status === "cancelled") {
        running = false;
        message = { key: p.status === "finished" ? "finished" : "stopped" };
        rescan();
      }
    });
    return () => { un.then((f) => f()); };
  });

  // DSpace's public demo and its published administrator account
  const DEMO = { base: "https://demo.dspace.org", user: "dspacedemo+admin@gmail.com", password: "dspace" };
  function useDemo() {
    base = DEMO.base;
    user = DEMO.user;
    password = DEMO.password;
  }

  // Université du Burundi: the address only; the person types their own login
  function useUB() {
    base = "https://repository.ub.edu.bi";
    if (user === DEMO.user) user = "";
    if (password === DEMO.password) password = "";
  }

  async function login(e: Event) {
    e.preventDefault();
    busy = true; message = null;
    try {
      account = await invoke<Account>("login", { base, user, password });
      localStorage.setItem("base", base);
      localStorage.setItem("user", user);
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

  async function pickFolder() {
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
      scan = await invoke<Scan>("scan", { folder, collection });
    } catch (err) {
      message = fromError(err);
    }
  }

  async function start() {
    running = true; message = null; log = []; current = null;
    try {
      await invoke("upload", { folder, collection });
    } catch (err) {
      message = fromError(err);
      running = false;
    }
  }

  async function stop() {
    await invoke("cancel");
    message = { key: "stopping" };
  }
</script>

<main>
  <div class="row between">
    <h1>DSpace Upload</h1>
    <select class="lang" aria-label="Language / Langue / Idioma / Lugha / اللغة" value={lang}
            onchange={(e) => setLang((e.currentTarget as HTMLSelectElement).value as Lang)}>
      {#each LANGS as l}<option value={l.code} lang={l.code}>{l.name}</option>{/each}
    </select>
  </div>
  <p class="lead">{t.lead}</p>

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
        {:else}{t.updateAvailable(update.version)}{#if running} {t.updateAfterRun}{/if}{/if}
        {#if updateError}<br /><span class="dim">{t.updateFailed} {updateError}</span>{/if}
      </span>
      <button class="primary" onclick={installUpdate} disabled={running || updatePct !== null}>{t.updateNow}</button>
    </div>
  {/if}

  {#if !account}
    <form class="card" onsubmit={login}>
      <div class="presets">
        <span class="dim">{t.quick}</span>
        <button type="button" onclick={useUB} disabled={busy}>{t.ub}</button>
        <button type="button" onclick={useDemo} disabled={busy}>{t.demo}</button>
      </div>
      <label>{t.repository} <input bind:value={base} placeholder="https://repository.example.org" required dir="ltr" /></label>
      <label>{t.email} <input bind:value={user} type="email" autocomplete="username" required dir="ltr" /></label>
      <label>{t.password} <input bind:value={password} type="password" autocomplete="current-password" required dir="ltr" /></label>
      <div class="row">
        <button type="submit" class="primary" disabled={busy}>{busy ? t.connecting : t.login}</button>
      </div>
      <p class="hint">{t.demoHint}</p>
    </form>
  {:else}
    <section class="card">
      <div class="row between">
        <span>{t.loggedInAs} <strong>{account.name}</strong> (<bdi dir="ltr">{account.email}</bdi>)</span>
        <button class="link" onclick={() => { account = null; scan = null; }} disabled={running}>{t.logout}</button>
      </div>

      <label>{t.collection}
        <select bind:value={collection} onchange={rescan} disabled={running || account.collections.length === 0}>
          {#each account.collections as c}
            <option value={c.uuid}>{c.name}</option>
          {/each}
        </select>
      </label>

      <div class="row">
        <button onclick={pickFolder} disabled={running}>{t.chooseFolder}</button>
        <span class="path" dir={folder ? "ltr" : undefined}>{folder || t.noFolder}</span>
      </div>

      {#if scan}
        <p class="summary">
          {t.inFolder(scan.total)} · {t.already(scan.done)} ·
          <strong>{t.toUpload(scan.todo.length)}</strong> ({mb(scan.bytes_todo)})
        </p>
      {/if}

      <div class="row">
        {#if !running}
          <button class="primary" onclick={start} disabled={!scan || scan.todo.length === 0 || !collection}>{t.start}</button>
        {:else}
          <button class="danger" onclick={stop}>{t.stop}</button>
        {/if}
      </div>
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
        </p>
        <ul class="log">
          {#each log as p}
            <li class={p.status}>
              {#if p.status === "submitted"}✓ <bdi dir="ltr">{p.file}</bdi> → <bdi dir="ltr">{p.handle ?? t.noHandle}</bdi>{p.archived ? "" : ` (${t.awaiting})`} <span class="dim">{p.seconds} s</span>
              {:else if p.status === "repaired"}✓ <bdi dir="ltr">{p.file}</bdi> → <bdi dir="ltr">{p.handle ?? t.noHandle}</bdi> <span class="dim">({t.repaired}) {p.seconds} s</span>
              {:else if p.status === "exists"}= <bdi dir="ltr">{p.file}</bdi>: <span class="dim">{t.exists}</span>
              {:else}✗ <bdi dir="ltr">{p.file}</bdi>: <bdi dir="ltr">{p.error}</bdi>{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {/if}

  {#if message}
    <p class="message">
      {#if message.key}{t[message.key]}{/if}
      {#if message.key && message.raw}<br /><span class="dim">{t.details}: {message.raw}</span>
      {:else if message.raw}{message.raw}{/if}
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
  .presets { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; padding-bottom: 10px; border-bottom: 1px solid #eef0f3; }
  .presets button { padding: 4px 10px; font-size: 13px; }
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
  .check { display: inline-flex; gap: 6px; align-items: center; font-weight: normal; }
  .check input { margin: 0; }
  .message { background: #fff7e0; border: 1px solid #ecd48a; padding: 10px 12px; border-radius: 6px; }
</style>
