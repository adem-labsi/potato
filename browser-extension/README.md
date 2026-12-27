# Agent Hub Browser Link

Lets the hub's agents use the browsers you have open (Zen, Brave, any Firefox or Chromium browser):
list tabs, open pages, read them, click, type, take screenshots and run JavaScript. The browser runs
normally: no `--remote-debugging-port`, no socat. The extension connects to the hub over a WebSocket;
agents reach it through the `browser` MCP server (`browser-mcp`) that every agent gets.

Only agents working for the hub user who paired a browser can use it. Changing that user's password
unpairs every browser.

## Install

**Brave** (or Chrome, Edge, Vivaldi): `brave://extensions` → turn on *Developer mode* → *Load unpacked* →
pick this `browser-extension` folder. It stays installed.

**Zen** (or Firefox): Zen only keeps signed extensions after a restart.
- Quick try: `about:debugging#/runtime/this-firefox` → *Load Temporary Add-on…* → pick `manifest.json`.
  It is removed when Zen restarts.
- To keep it: set `xpinstall.signatures.required` to `false` in `about:config`, zip the folder's contents
  (`cd browser-extension && zip -r ../agent-hub-link.xpi .`) and open the `.xpi` in Zen. Or sign it
  for yourself on addons.mozilla.org as an unlisted add-on (`npx web-ext sign --channel unlisted`).

## Pair

Click the extension's button → enter the hub address (the desktop app's hub is `http://localhost:4629`,
`run.sh` uses `http://localhost:4628`), a name for this browser (agents pick it with `browser: "zen"`),
your hub username and password → **Pair**. The password is only used once; the extension keeps a key.
Allow it on all sites when the browser asks (Zen: also under the add-on's *Permissions* tab).

## What agents can do

`browser_list`, `browser_tabs`, `browser_open`, `browser_navigate`, `browser_switch_tab`,
`browser_close_tab`, `browser_snapshot` (page text with `[e12]` refs), `browser_click`, `browser_type`,
`browser_press`, `browser_scroll`, `browser_screenshot`, `browser_eval`, `browser_wait`.

Your own font stays yours: if Zen/Firefox forces your font on every page ("Allow pages to choose their own
fonts" off), screenshots and `browser_eval` switch the site's fonts back on while the agent looks, and your
setting returns 8 seconds after its last look (the tabs you have open show the site's fonts for that moment).
Chromium browsers can't force a font, so pages there always use their own.

Limits: clicks and keys are page events, not real mouse and keyboard input, so a few sites ignore them;
frames inside a page aren't read; `browser_eval` on a site with a strict content security policy works in
Brave (through its debugger, which shows a notice bar while it runs) but not in Zen. Browser pages such as
`about:` / `brave://` and extension stores can't be read or scripted.
