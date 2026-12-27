// Player mods: WebAssembly modules that plug into the game's hooks, and the
// menu that installs them. See mods-sdk/README.md for the format.
(() => {
  const encoder = new TextEncoder(), decoder = new TextDecoder();
  let running = [], out = [];

  // --- storage ---
  const database = () => new Promise((ok, fail) => {
    const open = indexedDB.open("horizon-mods", 1);
    open.onupgradeneeded = () => open.result.createObjectStore("kv");
    open.onsuccess = () => ok(open.result);
    open.onerror = () => fail(open.error);
  });
  async function stored(value) {
    const db = await database();
    return new Promise((ok, fail) => {
      const tx = db.transaction("kv", value ? "readwrite" : "readonly");
      const request = value ? tx.objectStore("kv").put(value, "mods") : tx.objectStore("kv").get("mods");
      tx.oncomplete = () => ok(value ? value : request.result || []);
      tx.onerror = () => fail(tx.error);
    });
  }

  // --- a mod's zip: mod.json and mod.wasm ---
  async function unzip(buffer) {
    const view = new DataView(buffer), files = {};
    let end = buffer.byteLength - 22;
    while (end >= 0 && view.getUint32(end, true) !== 0x06054b50) end--;
    if (end < 0) throw new Error("not a zip file");
    let at = view.getUint32(end + 16, true);
    for (let n = view.getUint16(end + 10, true); n > 0; n--) {
      const method = view.getUint16(at + 10, true), size = view.getUint32(at + 20, true);
      const nameLength = view.getUint16(at + 28, true), local = view.getUint32(at + 42, true);
      const name = decoder.decode(new Uint8Array(buffer, at + 46, nameLength));
      const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
      let data = buffer.slice(start, start + size);
      if (method === 8) {
        const stream = new Blob([data]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
        data = await new Response(stream).arrayBuffer();
      }
      files[name] = data;
      at += 46 + nameLength + view.getUint16(at + 30, true) + view.getUint16(at + 32, true);
    }
    return files;
  }
  async function install(buffer) {
    const files = await unzip(buffer);
    if (!files["mod.json"] || !files["mod.wasm"]) throw new Error("needs mod.json and mod.wasm");
    const meta = JSON.parse(decoder.decode(files["mod.json"]));
    if (!meta.id || !meta.name) throw new Error("mod.json needs an id and a name");
    await WebAssembly.compile(files["mod.wasm"]);
    const config = {};
    for (const s of meta.settings || []) config[s.key] = s.default;
    return { meta, wasm: files["mod.wasm"], enabled: true, config };
  }

  // --- running ---
  async function start(mod) {
    let memory;
    const text = (at, length) =>
      decoder.decode(new Uint8Array(memory.buffer, at, length).slice()).replace(/[\t\n\r]/g, " ");
    const horizon = {
      chat: (at, length) => out.push("C\t" + text(at, length)),
      action_bar: (at, length) => out.push("A\t" + text(at, length)),
      log: (at, length) => console.log(`[${mod.meta.id}] ${text(at, length)}`),
      config: (at, length) => Number(mod.config[text(at, length)] ?? 0),
      fill: (x, y, w, h, color) => out.push(["F", x, y, w, h, color >>> 0].join("\t")),
      text: (x, y, at, length, color) => out.push(["T", x, y, color >>> 0, text(at, length)].join("\t")),
    };
    const { instance } = await WebAssembly.instantiate(mod.wasm, { horizon });
    memory = instance.exports.memory;
    const loaded = { id: mod.meta.id, exports: instance.exports };
    loaded.exports.on_load?.();
    running.push(loaded);
  }

  // Called by the game: 0 a tick (x, y, z), 1 a HUD frame (width, height),
  // 2 a key press. Returns what the mods asked for, one command a line.
  function event(kind, a, b, c) {
    for (const mod of running) {
      const hook = mod.exports[["on_tick", "on_draw", "on_key"][kind]];
      if (!hook) continue;
      try {
        hook(a, b, c);
      } catch (error) {
        console.error(`Mod ${mod.id} crashed and was stopped`, error);
        running = running.filter((other) => other !== mod);
      }
    }
    // Messages from on_load wait for the first tick, when there is a chat.
    if (kind !== 0) {
      const now = out.filter((line) => line[0] === "F" || line[0] === "T");
      out = out.filter((line) => line[0] === "C" || line[0] === "A").slice(-20);
      return now.join("\n");
    }
    const result = out.join("\n");
    out = [];
    return result;
  }

  // ?nomods starts without them, in case one hangs the game.
  async function boot() {
    if (new URLSearchParams(location.search).has("nomods")) return;
    for (const mod of await stored()) {
      if (mod.enabled) await start(mod).catch((e) => console.error(`Mod ${mod.meta.id}`, e));
    }
  }

  // Native mods are whole builds of the game, one a folder of the mods site
  // (same origin, so they share worlds and settings).
  const GAME = "/horizon-web-pages/", CATALOGS = ["/horizon-mods/catalog.json"];
  async function catalog() {
    const lists = await Promise.all(CATALOGS.map((url) => fetch(url, { cache: "no-store" })
      .then((r) => (r.ok ? r.json() : []))
      .then((mods) => mods.map((m) => ({ ...m, url: new URL(`${m.id}/`, new URL(url, location.href)).href })))
      .catch(() => [])));
    return lists.flat();
  }
  async function nativeMods(section) {
    const playing = document.querySelector('meta[name="horizon-mod"]')?.content;
    const go = (textContent, url) => element("button", { textContent, style: "float:right",
      onclick: () => { location.href = url; } });
    section.replaceChildren(element("h3", { textContent: "Native mods (one at a time)" }));
    if (playing) section.append(element("div", {}, go("Play without mod", GAME), `Playing with: ${playing}`));
    const found = await catalog();
    if (!found.length) section.append(element("p", { textContent: "None published yet." }));
    for (const mod of found) {
      section.append(element("div", { style: "border-top:1px solid #444;padding:8px 0;overflow:auto" },
        go("Play mod", mod.url), element("b", { textContent: mod.name }),
        element("div", { textContent: mod.description || "" })));
    }
  }

  // --- the menu ---
  const element = (tag, properties = {}, ...children) => {
    const e = Object.assign(document.createElement(tag), properties);
    e.append(...children);
    return e;
  };
  async function open() {
    if (document.getElementById("mods")) return;
    // Edits stay in this list until "Apply mods".
    let mods = await stored();
    const list = element("div"), note = element("p"), native = element("div");
    const dialog = element("dialog", { id: "mods" });
    dialog.style.cssText = "width:min(560px,90vw);max-height:80vh;background:#1d1d1d;color:#eee;" +
      "border:2px solid #888;font:14px/1.5 system-ui,sans-serif";
    const render = () => {
      list.replaceChildren(...(mods.length ? mods.map(row) : [element("p", { textContent: "No mods yet." })]));
    };
    const changed = () => { note.textContent = "Press Apply mods to use your changes."; };
    const setting = (mod, s) => {
      const box = s.type === "bool";
      const input = element("input", { type: box ? "checkbox" : "number" });
      if (box) input.checked = !!mod.config[s.key];
      else Object.assign(input, { value: mod.config[s.key], min: s.min ?? "", max: s.max ?? "" });
      input.onchange = () => {
        mod.config[s.key] = box ? input.checked : Number(input.value);
        changed();
      };
      return element("label", { style: "display:block;margin-left:24px" }, `${s.label || s.key} `, input);
    };
    const row = (mod) => {
      const enabled = element("input", { type: "checkbox", checked: mod.enabled });
      enabled.onchange = () => { mod.enabled = enabled.checked; changed(); };
      const remove = element("button", { textContent: "Remove", style: "float:right" });
      remove.onclick = () => { mods = mods.filter((m) => m !== mod); changed(); render(); };
      return element("div", { style: "border-top:1px solid #444;padding:8px 0" },
        remove,
        element("label", {}, enabled, element("b", { textContent: ` ${mod.meta.name} ${mod.meta.version || ""}` })),
        element("div", { textContent: mod.meta.description || "" }),
        ...(mod.meta.settings || []).map((s) => setting(mod, s)));
    };
    const file = element("input", { type: "file", accept: ".zip", hidden: true });
    file.onchange = async () => {
      try {
        const added = await install(await file.files[0].arrayBuffer());
        const old = mods.find((m) => m.meta.id === added.meta.id);
        // An update keeps the player's settings.
        if (old) Object.assign(added.config, old.config);
        mods = [...mods.filter((m) => m !== old), added];
        changed();
        render();
      } catch (error) {
        note.textContent = `Could not add that mod: ${error.message}`;
      }
      file.value = "";
    };
    const button = (textContent, onclick) => element("button", { textContent, onclick, style: "margin-right:8px" });
    dialog.append(
      element("h2", { textContent: "Mods" }),
      native,
      element("h3", { textContent: "Your mods" }),
      element("p", { textContent: "Only add mods from people you trust." }),
      list, note, file,
      button("Upload mod", () => file.click()),
      button("Apply mods", async () => { await stored(mods); location.reload(); }),
      button("Close", () => dialog.close()));
    dialog.onclose = () => dialog.remove();
    document.body.append(dialog);
    render();
    nativeMods(native);
    // A modal dialog shows above the fullscreen game.
    dialog.showModal();
  }

  const api = { event, open, boot, install, start };
  if (typeof window !== "undefined") {
    window.horizonMods = api;
    boot().catch((e) => console.error("Mods", e));
  } else module.exports = api;
})();
