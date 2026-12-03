<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { open } from "@tauri-apps/plugin-dialog";
  import { onMount } from "svelte";

  type Collection = { uuid: string; name: string };
  type Account = { name: string; email: string; base: string; collections: Collection[] };
  type Scan = { total: number; done: number; todo: { rel: string; size: number }[]; bytes_todo: number };
  type Progress = {
    index: number; total: number; file: string; status: string;
    handle: string | null; error: string | null; seconds: number;
    bytes_done: number; bytes_total: number;
  };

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
  let message = $state("");
  let log = $state<Progress[]>([]);
  let current = $state<Progress | null>(null);
  let errors = $derived(log.filter((p) => p.status === "error").length);
  let uploaded = $derived(log.filter((p) => p.status === "submitted").length);

  const mb = (b: number) => (b / 1e6).toFixed(1) + " MB";

  onMount(() => {
    const un = listen<Progress>("progress", (e) => {
      const p = e.payload;
      current = p;
      if (p.status === "submitted" || p.status === "error") log = [p, ...log].slice(0, 500);
      if (p.status === "finished" || p.status === "cancelled") {
        running = false;
        message = p.status === "finished" ? "Finished." : "Stopped. Start again to continue where it left off.";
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
    busy = true; message = "";
    try {
      account = await invoke<Account>("login", { base, user, password });
      localStorage.setItem("base", base);
      localStorage.setItem("user", user);
      if (!account.collections.some((c) => c.uuid === collection)) collection = account.collections[0]?.uuid ?? "";
      if (account.collections.length === 0)
        message = "Logged in, but this account administers no collection. Ask the repository administrator to make it a collection administrator.";
      await rescan();
    } catch (err) {
      message = String(err);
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
      message = String(err);
    }
  }

  async function start() {
    running = true; message = ""; log = []; current = null;
    try {
      await invoke("upload", { folder, collection });
    } catch (err) {
      message = String(err);
      running = false;
    }
  }

  async function stop() {
    await invoke("cancel");
    message = "Stopping after the current file…";
  }
</script>

<main>
  <h1>DSpace Upload</h1>
  <p class="lead">Uploads every file in a folder to a DSpace collection. Each item gets the file name as its title and the file's modification time as its description; nothing else.</p>

  {#if !account}
    <form class="card" onsubmit={login}>
      <label>Repository <input bind:value={base} placeholder="https://repository.example.org" required /></label>
      <label>Email <input bind:value={user} type="email" autocomplete="username" required /></label>
      <label>Password <input bind:value={password} type="password" autocomplete="current-password" required /></label>
      <div class="row">
        <button type="submit" class="primary" disabled={busy}>{busy ? "Connecting…" : "Log in"}</button>
        <button type="button" onclick={useUB} disabled={busy}>Université du Burundi</button>
        <button type="button" onclick={useDemo} disabled={busy}>Use demo server</button>
      </div>
      <p class="hint">The demo server (demo.dspace.org) is public and reset regularly: try it with dummy files only, never real documents.</p>
    </form>
  {:else}
    <section class="card">
      <div class="row between">
        <span>Logged in as <strong>{account.name}</strong> ({account.email})</span>
        <button class="link" onclick={() => { account = null; scan = null; }} disabled={running}>Log out</button>
      </div>

      <label>Collection
        <select bind:value={collection} onchange={rescan} disabled={running || account.collections.length === 0}>
          {#each account.collections as c}
            <option value={c.uuid}>{c.name}</option>
          {/each}
        </select>
      </label>

      <div class="row">
        <button onclick={pickFolder} disabled={running}>Choose folder…</button>
        <span class="path">{folder || "No folder chosen"}</span>
      </div>

      {#if scan}
        <p class="summary">
          {scan.total} files in the folder · {scan.done} already uploaded ·
          <strong>{scan.todo.length} to upload</strong> ({mb(scan.bytes_todo)})
        </p>
      {/if}

      <div class="row">
        {#if !running}
          <button class="primary" onclick={start} disabled={!scan || scan.todo.length === 0 || !collection}>Start upload</button>
        {:else}
          <button class="danger" onclick={stop}>Stop</button>
        {/if}
      </div>
    </section>

    {#if current && (running || log.length)}
      <section class="card">
        <progress max={current.bytes_total || 1} value={current.bytes_done}></progress>
        <p class="summary">
          {#if running && current.status === "uploading"}
            {current.index} of {current.total}: {current.file}
          {/if}
          <br />{uploaded} uploaded{errors ? `, ${errors} failed` : ""} · {mb(current.bytes_done)} of {mb(current.bytes_total)}
        </p>
        <ul class="log">
          {#each log as p}
            <li class={p.status}>
              {#if p.status === "submitted"}✓ {p.file} → {p.handle ?? "(no handle)"} <span class="dim">{p.seconds} s</span>
              {:else}✗ {p.file}: {p.error}{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}
  {/if}

  {#if message}<p class="message">{message}</p>{/if}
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
  .row { display: flex; gap: 10px; align-items: center; }
  .between { justify-content: space-between; }
  .path { font-family: ui-monospace, monospace; font-size: 13px; color: #555c6b; word-break: break-all; }
  .summary { margin: 0; }
  progress { width: 100%; height: 14px; }
  .log { list-style: none; margin: 0; padding: 0; max-height: 280px; overflow: auto; font-size: 13px; }
  .log li { padding: 2px 0; }
  .log li.error { color: #b3261e; }
  .dim { color: #8a90a0; }
  .message { background: #fff7e0; border: 1px solid #ecd48a; padding: 10px 12px; border-radius: 6px; }
</style>
