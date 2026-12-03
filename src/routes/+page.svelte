<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { open } from "@tauri-apps/plugin-dialog";
  import { check, type Update } from "@tauri-apps/plugin-updater";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { getVersion } from "@tauri-apps/api/app";
  import { onMount } from "svelte";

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
      lead: "Uploads every file in a folder to a DSpace collection. Each item gets the file name as its title and the file's modification time as its description. If the collection's form requires a date and a type, they are set to 2211 and \"Other\" as placeholders, to be corrected later.",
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
    },
    fr: {
      lead: `Téléverse chaque fichier d’un dossier dans une collection DSpace. Chaque élément reçoit le nom du fichier comme titre et la date de modification du fichier comme description. Si le formulaire de la collection exige une date et un type, ils sont fixés à 2211 et «${NB}Other${NB}» comme valeurs provisoires, à corriger plus tard.`,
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
    },
  };
  type Lang = keyof typeof T;
  type Key = { [K in keyof typeof T.en]: (typeof T.en)[K] extends string ? K : never }[keyof typeof T.en];
  const startLang = (localStorage.getItem("lang") as Lang | null) ?? (navigator.language.toLowerCase().startsWith("fr") ? "fr" : "en");
  let lang = $state<Lang>(startLang in T ? startLang : "en");
  let t = $derived(T[lang]);
  function setLang(l: Lang) { lang = l; localStorage.setItem("lang", l); }
  $effect(() => { document.documentElement.lang = lang; });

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
    <div class="lang" role="group" aria-label="Language / Langue">
      <button class:active={lang === "en"} onclick={() => setLang("en")} lang="en">English</button>
      <button class:active={lang === "fr"} onclick={() => setLang("fr")} lang="fr">Français</button>
    </div>
  </div>
  <p class="lead">{t.lead}</p>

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
      <label>{t.repository} <input bind:value={base} placeholder="https://repository.example.org" required /></label>
      <label>{t.email} <input bind:value={user} type="email" autocomplete="username" required /></label>
      <label>{t.password} <input bind:value={password} type="password" autocomplete="current-password" required /></label>
      <div class="row">
        <button type="submit" class="primary" disabled={busy}>{busy ? t.connecting : t.login}</button>
      </div>
      <p class="hint">{t.demoHint}</p>
    </form>
  {:else}
    <section class="card">
      <div class="row between">
        <span>{t.loggedInAs} <strong>{account.name}</strong> ({account.email})</span>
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
        <span class="path">{folder || t.noFolder}</span>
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
            {t.nOfM(current.index, current.total)} {current.file}<br /><span class="warn">{t.retrying} {current.error}</span>
          {:else if running && current.status === "uploading"}
            {t.nOfM(current.index, current.total)} {current.file}
          {/if}
          <br />{t.uploadedN(uploaded)}{errors ? t.failedN(errors) : ""} · {t.bytesOf(mb(current.bytes_done), mb(current.bytes_total))}
        </p>
        <ul class="log">
          {#each log as p}
            <li class={p.status}>
              {#if p.status === "submitted"}✓ {p.file} → {p.handle ?? t.noHandle}{p.archived ? "" : ` (${t.awaiting})`} <span class="dim">{p.seconds} s</span>
              {:else if p.status === "repaired"}✓ {p.file} → {p.handle ?? t.noHandle} <span class="dim">({t.repaired}) {p.seconds} s</span>
              {:else if p.status === "exists"}= {p.file}: <span class="dim">{t.exists}</span>
              {:else}✗ {p.file}: {p.error}{/if}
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
      </button>
      {#if checkState === "latest"}<br />{t.upToDate}
      {:else if checkState && checkState !== "checking"}<br />{t.checkFailed} {checkState}{/if}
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
  .lang { display: flex; gap: 0; }
  .lang button { padding: 3px 10px; font-size: 13px; border-radius: 0; }
  .lang button:first-child { border-radius: 6px 0 0 6px; }
  .lang button:last-child { border-radius: 0 6px 6px 0; border-left: none; }
  .lang button.active { background: #1f5fbf; border-color: #1f5fbf; color: #fff; }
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
  .message { background: #fff7e0; border: 1px solid #ecd48a; padding: 10px 12px; border-radius: 6px; }
</style>
