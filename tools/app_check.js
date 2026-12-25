// Drives the real window: opens the file from the command line and uses every main feature.
// Run by tools/app_check.py. Reports one line per step and fails on the first problem.
(async () => {
  const say = (text, exit) => window.__TAURI_INTERNALS__.invoke("automation", { text, exit });
  const all = (selector, root = document) => [...root.querySelectorAll(selector)];
  const one = (selector) => document.querySelector(selector);
  // Tabs in the background are hidden, but keep their place.
  const isVisible = (element) => element.offsetParent && getComputedStyle(element).visibility === "visible";
  const button = (text) => all("button").find((b) => b.textContent.trim() === text && isVisible(b));
  const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
  // A window that is covered, or on a locked screen, gets no frames.
  const frame = () =>
    new Promise((done) => {
      requestAnimationFrame(done);
      setTimeout(done, 50);
    });
  const until = async (what, test, limit = 60_000) => {
    const start = performance.now();
    for (;;) {
      const value = test();
      if (value) return value;
      if (performance.now() - start > limit) throw new Error(`timeout: ${what}`);
      await frame();
    }
  };
  const timed = async (name, run) => {
    const start = performance.now();
    const detail = await run();
    await say(JSON.stringify({ step: name, ms: Math.round((performance.now() - start) * 10) / 10, detail }));
    // Time to measure the memory.
    await sleep(window.__check?.pause ?? 0);
  };
  const setValue = (element, value) => {
    const { prototype } = element.tagName === "TEXTAREA" ? HTMLTextAreaElement : HTMLInputElement;
    Object.getOwnPropertyDescriptor(prototype, "value").set.call(element, value);
    element.dispatchEvent(new Event("input", { bubbles: true }));
  };
  const cells = () => all(".pane:not([data-off]) .row .cell");
  const loaded = () => cells().length > 0 && !one(".pane:not([data-off]) .wait") && cells()[0].innerText;
  const foot = () => one(".pane:not([data-off]) .foot").innerText;
  const finished = () => !/Stop|Running/.test(foot()) && !one(".pane:not([data-off]) .bar .spin");
  const type = (text) => {
    one(".pane:not([data-off]) .cm-content").focus();
    document.execCommand("selectAll");
    document.execCommand("insertText", false, text);
  };
  const run = async (sql) => {
    type(sql);
    await sleep(50);
    button("Run").click();
    await until("query starts", () => /Running/.test(foot()) || finished(), 5000);
    await until("query ends", finished);
    const failed = one(".pane:not([data-off]) .cover.err");
    if (failed) throw new Error(failed.innerText);
    return foot().split("\n").slice(0, 2).join(", ");
  };
  /** Changes the first record. `edit` in the config names the entity and a text column. */
  const change = async (value) => {
    const position = () => all(".h .title").findIndex((h) => h.innerText.trim() === window.__check.edit[1]) + 1;
    const column = await until("text column", position, 5000);
    const cell = () => all(".row")[0].querySelectorAll(".cell")[column - 1];
    cell().dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    setValue(await until("value form", () => one(".pop textarea"), 5000), value);
    await sleep(30);
    button("Done").click();
    await until("pending change", () => one(".pending") && cell().innerText === value, 5000);
    return cell;
  };
  const edit = async (config) => {
    const { invoke, transformCallback } = window.__TAURI_INTERNALS__;
    const request = (body) =>
      invoke("request", { body: JSON.stringify(body), events: `__CHANNEL__:${transformCallback(() => {})}` });
    if (config.library) await request({ cmd: "set_library", path: config.library });
    const { version, path } = await request({ cmd: "library" });
    if (!version) throw new Error("the app has no ObjectBox library");
    button("Data").click();
    const [entity] = config.edit;
    all(".ents button").find((b) => b.innerText.split("\n")[0] === entity).click();
    await until("data", () => one(".bar h1").innerText === entity && loaded() && finished(), 10_000);
    await timed(`edit with ${path ? "library" : "the included library"} ${version}`, async () => {
      if (one(".top.editing")) throw new Error("editing is on before it was asked for");
      const cell = await change("Edited by the check");
      if (!one(".top.editing")) throw new Error("double-click did not switch editing on");
      button("Review").click();
      (await until("checked", () => { const b = button("Apply 1 change"); return b && !b.disabled && b; })).click();
      await until("applied", () => !one("dialog[open]") && !one(".pending"), 10_000);
      await until("the new value in the grid", () => loaded() && cell().innerText === "Edited by the check", 10_000);
      return (await request({ cmd: "backups", path: null })).length + " backup";
    });
  };
  /** Right-click, an UPDATE that starts from the value in the file, and the Delete key. */
  const editWithSql = () => timed("update with SQL, delete with the key", async () => {
    const [entity, name] = window.__check.edit;
    const column = all(".h .title").findIndex((h) => h.innerText.trim() === name);
    const cell = (row) => all(".row")[row].querySelectorAll(".cell")[column];
    const gone = all(".row")[1].querySelector(".cell").innerText;
    const { left, top } = cell(0).getBoundingClientRect();
    cell(0).dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: left + 9, clientY: top + 9 }));
    (await until("menu", () => button("Update with SQL"), 5000)).click();
    const editor = await until("editor", () => one(".pane:not([data-off]) .cm-content"), 5000);
    const sql = await until("statement", () => editor.innerText.includes("WHERE") && editor.innerText, 5000);
    if (!sql.startsWith(`UPDATE ${entity}\nSET ${name} = 'Edited by the check'\nWHERE`)) throw new Error(`statement: ${sql}`);
    await run(sql.replace("by the check", "with SQL"));
    await until("proposed change", () => one(".pending b")?.innerText === "1 changed", 5000);
    button("Data").click();
    await until("data", () => loaded() && cell(0).innerText === "Edited with SQL", 5000);
    cell(1).click();
    await sleep(30);
    one(".pane:not([data-off]) [role=grid]").dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }));
    await until("deleted row", () => one(".pending b")?.innerText === "1 changed, 1 deleted", 5000);
    button("Review").click();
    (await until("checked", () => { const b = button("Apply 2 changes"); return b && !b.disabled && b; })).click();
    await until("applied", () => !one("dialog[open]") && !one(".pending"), 10_000);
    await until("grid without the record", () => loaded() && cell(0).innerText === "Edited with SQL" && all(".row")[1].querySelector(".cell").innerText !== gone, 10_000);
    return sql.split("\n")[1];
  });
  /** One value for two ticked rows. */
  const editSelected = () => timed("one value for selected rows", async () => {
    const column = all(".h .title").findIndex((h) => h.innerText.trim() === window.__check.edit[1]);
    const cell = (row) => all(".row")[row].querySelectorAll(".cell")[column];
    for (const row of [1, 2]) all(".row")[row].querySelector("input").click();
    const { left, top } = cell(1).getBoundingClientRect();
    cell(1).dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: left + 9, clientY: top + 9 }));
    const item = () => all(".pop button").find((b) => b.textContent.startsWith("Edit selected (2)"));
    (await until("menu", item, 5000)).click();
    setValue(await until("value form", () => one(".pop textarea"), 5000), "The same");
    await sleep(30);
    button("Done").click();
    await until("two changes", () => one(".pending b")?.innerText === "2 changed" && cell(1).innerText === "The same" && cell(2).innerText === "The same", 5000);
    for (const row of [1, 2]) all(".row")[row].querySelector("input").click();
    button("Review").click();
    (await until("checked", () => { const b = button("Apply 2 changes"); return b && !b.disabled && b; })).click();
    await until("applied", () => !one("dialog[open]") && !one(".pending"), 10_000);
    await until("the value in the grid", () => loaded() && cell(2).innerText === "The same", 10_000);
  });
  /** The window must ask before it closes with changes. The app then ends by itself. */
  const close = async () => {
    await change("Never written");
    const invoke = window.__TAURI_INTERNALS__.invoke;
    invoke("automation_close");
    await until("question before closing", () => one("dialog[open]")?.innerText.includes("Discard 1 change?"), 5000);
    button("Keep editing").click();
    await until("still open", () => !one("dialog[open]") && one(".pending"));
    if (navigator.userAgent.includes("Mac")) {
      invoke("automation_terminate");
      await until("question before quitting in the Dock", () => one("dialog[open]"), 5000);
      button("Keep editing").click();
      await until("not quit", () => !one("dialog[open]") && one(".pending"));
    }
    invoke("automation_close");
    await until("second question", () => one("dialog[open]"), 5000);
    await say("PASS");
    all("dialog[open] button").find((b) => b.textContent.trim() === "Discard").click();
    await sleep(10_000);
    throw new Error("the app did not quit");
  };
  try {
    const config = window.__check ?? {};
    await timed("file open, first rows visible", async () => {
      await until("first rows", loaded);
      return one(".bar h1").innerText;
    });
    await timed("all entities counted", () => until("counts", () => all(".ents button").length && !one(".ents .n:empty")).then(() => all(".ents button").length));
    const name = config.entity ?? one(".bar h1").innerText;
    all(".ents button").find((b) => b.innerText.split("\n")[0] === name).click();
    await until("entity", () => one(".bar h1").innerText === name && loaded() && finished());

    // Presses the scrollbar at a fraction of its height.
    const scrollTo = (part) => {
      const track = one(".pane:not([data-off]) .track");
      if (!track) return;
      const { top, height } = track.getBoundingClientRect();
      const at = { clientY: top + part * height, button: 0, pointerId: 1, bubbles: true };
      track.setPointerCapture = () => {};
      track.dispatchEvent(new PointerEvent("pointerdown", at));
      track.dispatchEvent(new PointerEvent("lostpointercapture", at));
    };
    await timed("jump to the last row", async () => {
      scrollTo(1);
      await sleep(0);
      await until("last rows", loaded);
      return all(".row").at(-1).querySelector(".cell").innerText;
    });
    await timed("60 jumps while scrolling", async () => {
      for (let i = 1; i <= 60; i++) {
        scrollTo((i * 0.317) % 1);
        await new Promise((done) => setTimeout(done, 16));
      }
      await until("rows", loaded);
    });
    await timed("record panel", async () => {
      (all(".row")[5] ?? all(".row")[0]).click();
      return (await until("record", () => all(".rec").length)) + " fields";
    });

    const column = config.sort ?? all(".h .title")[1].innerText.trim();
    await timed(`sort by ${column}`, async () => {
      all(".h .title").find((h) => h.innerText.trim() === column).click();
      (await until("menu", () => button("Sort descending"))).click();
      await sleep(30);
      await until("sorted", () => finished() && loaded());
      return foot().split("\n")[0];
    });
    const [filterColumn, filterText] = config.filter ?? [null, "a"];
    await timed(`filter containing ${filterText}`, async () => {
      button("Filter").click();
      const column = await until("form", () => one('.pop [aria-label="Column"]'));
      column.click();
      const wanted = filterColumn ?? column.innerText.trim();
      const option = () => all(".options > div").find((o) => o.innerText.trim() === wanted);
      (await until("column list", option)).click();
      await until("column chosen", () => !one(".options") && column.innerText.trim() === wanted);
      setValue(await until("value", () => one(".pop input")), filterText);
      await sleep(20);
      button("Add filter").click();
      await sleep(30);
      await until("filtered", () => finished());
      return one(".bar").innerText.split("\n").slice(0, 2).join(" ");
    });

    button("SQL").click();
    await until("editor", () => one(".pane:not([data-off]) .cm-content"));
    for (const [label, sql] of config.queries ?? []) await timed(label, () => run(sql));

    await timed("new tab from quick search", async () => {
      const before = all(".tab").length;
      one(".seek").click();
      setValue(await until("palette", () => one(".pal input")), "new sql");
      await sleep(50);
      one(".pal .on").click();
      await until("new tab", () => all(".tab").length === before + 1);
    });
    await timed("every language", async () => {
      const seen = [];
      for (const name of ["Tiếng Việt", "简体中文", "Русский", "日本語", "English"]) {
        one(".seek").click();
        setValue(await until("palette", () => one(".pal input")), name);
        await until("language found", () => one(".pal .on")?.innerText.includes(name));
        one(".pal .on").click();
        await until("palette closed", () => !one(".pal"));
        await sleep(50);
        if (one(".toast")) throw new Error(`${name}: ${one(".toast").innerText}`);
        seen.push(document.documentElement.lang);
      }
      if (new Set(seen).size !== 5) throw new Error(`languages: ${seen}`);
      return seen.join(" ");
    });
    await timed("light and dark", async () => {
      const seen = [];
      one(".settings-button button").click();
      for (const name of ["Dark", "Light", "System"]) {
        (await until("settings", () => button(name))).click();
        await sleep(100);
        if (one(".toast")) throw new Error(`${name}: ${one(".toast").innerText}`);
        seen.push(document.documentElement.dataset.theme);
      }
      one(".veil").dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
      await until("settings closed", () => !one(".settings"));
      if (seen[0] !== "dark" || seen[1] !== "light") throw new Error(`themes: ${seen}`);
      return seen.join(" ");
    });
    if (config.queries) await timed("history", async () => {
      button("History").click();
      const entries = (await until("entries", () => all(".hist").length)) + " entries";
      button("History").click();
      return entries;
    });
    await timed("about", async () => {
      one(".seek").click();
      const field = await until("palette", () => one(".pal input"));
      setValue(field, "about");
      await sleep(50);
      field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
      const text = (await until("about", () => one(".about dl"))).parentElement.innerText;
      for (const part of ["Version", "Chung Tran", "chungtran4078/ObjectBoxBrowser"]) {
        if (!text.includes(part)) throw new Error(`About lacks ${part}`);
      }
      all(".about button")[0].click();
      return text.split("\n").filter(Boolean)[1];
    });
    const edits = config.edit;
    if (edits) await edit(config);
    if (edits) await editWithSql();
    if (edits) await editSelected();
    await sleep(config.idle ?? 0);
    await say("idle");
    await sleep(window.__check?.pause ?? 0);
    if (edits) await close();
    else await say("PASS", 0);
  } catch (error) {
    await say(`FAIL ${error.message}\n${document.body.innerText.slice(0, 800)}`, 1);
  }
})();
