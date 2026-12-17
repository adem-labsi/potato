// Glue between the app window and the ArtCraft web builds (third-party WebAssembly apps that only run in a
// web page): shows the app in a frame, opens hub files in it and stores its saves in the project.
// Talks to QML through console messages ("hub:{json}") and the hubGlue functions.
function hubGlueStart(cfg) {
	if (window.hubGlue) return;
	const say = (type, data) => console.log('hub:' + JSON.stringify({ type, ...data }));
	const { app, folder, project } = cfg;
	const dirOf = (p) => (p.includes('/') ? p.slice(0, p.lastIndexOf('/')) : '');
	const baseOf = (p) => p.split('/').pop();
	const label = (p) => (curRoot === 'shared' ? `/shared/${p}` : folder && p.startsWith(`${folder}/`) ? p.slice(folder.length + 1) : p);
	const flash = (text, tone = 'ok') => say('status', { text, tone });
	const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
	let ready = false, booted = false, current = null, curRoot = 'me', pending = null;

	document.documentElement.innerHTML = '<head></head><body style="margin:0;background:#1b1b1b;overflow:hidden"></body>';
	const frame = document.createElement('iframe');
	frame.style.cssText = 'border:0;width:100vw;height:100vh;display:block';
	frame.allow = 'fullscreen; clipboard-read; clipboard-write';

	async function open(root, path) {
		if (!ready) return void (pending = [root, path]);
		flash(`Opening ${baseOf(path)}…`, 'info');
		const res = await fetch(`/api/files/raw?root=${root}&path=${encodeURIComponent(path)}`).catch(() => null);
		if (!res?.ok) return flash(`Could not read ${path}`, 'err');
		const bytes = await res.arrayBuffer();
		if (app.bridge) frame.contentWindow.postMessage({ type: `${app.id}:open`, name: baseOf(path), bytes }, location.origin, [bytes]);
		else if (!(await dropInto(baseOf(path), bytes))) return flash(`${app.name} didn't take the file; try “Send again”`, 'err');
		current = path;
		curRoot = root;
		say('opened', { root, path });
		say('dirty', { dirty: false });
		flash(`Opened ${label(path)}`);
	}

	async function save(name, saveAs, bytes) {
		// Save over the open file; Save As and exports land next to it under their own name.
		const dir = current ? dirOf(current) : folder;
		const target = !saveAs && current && baseOf(current) === name ? current : (dir ? `${dir}/` : '') + name;
		flash(`Saving ${label(target)}…`, 'info');
		const url = `/api/files/raw?root=${curRoot}&project=${project}&path=${encodeURIComponent(target)}`;
		const res = await fetch(url, { method: 'PUT', body: bytes }).catch(() => null);
		if (!res?.ok) return flash(`Saving ${label(target)} failed`, 'err');
		if (saveAs || !current) {
			current = target;
			say('opened', { root: curRoot, path: target });
		}
		if (target === current) say('dirty', { dirty: false });
		flash(`Saved to ${label(target)}`);
		say('saved', {});
	}

	// ---- apps without the bridge: files are dropped on their canvas, downloads are caught as saves
	const MIME = {
		png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp', gif: 'image/gif', svg: 'image/svg+xml',
		wav: 'audio/wav', mp3: 'audio/mpeg', flac: 'audio/flac', ogg: 'audio/ogg', m4a: 'audio/mp4', mp4: 'video/mp4',
		webm: 'video/webm', mov: 'video/quicktime', pdf: 'application/pdf'
	};
	async function dropInto(name, bytes) {
		const w = frame.contentWindow, doc = frame.contentDocument;
		let canvas = null;
		for (let i = 0; i < 80 && !(canvas = doc.querySelector('canvas')); i++) await sleep(250);
		if (!canvas) return false;
		if (!booted) {
			await sleep(2500); // first open: let the app finish starting
			booted = true;
		}
		const dt = new w.DataTransfer();
		dt.items.add(new w.File([bytes], name, { type: MIME[name.split('.').pop().toLowerCase()] ?? '' }));
		const r = canvas.getBoundingClientRect();
		for (const type of ['dragenter', 'dragover', 'drop'])
			canvas.dispatchEvent(new w.DragEvent(type, { bubbles: true, cancelable: true, composed: true, dataTransfer: dt, clientX: r.width / 2, clientY: r.height / 2 }));
		return true;
	}

	function captureSaves() {
		const w = frame.contentWindow;
		if (w.__hubSaves) return;
		w.__hubSaves = true;
		const grab = async (href, name) => {
			try {
				save(name || 'untitled', true, await (await w.fetch(href)).arrayBuffer());
			} catch {
				flash(`Couldn't capture ${name}`, 'err');
			}
		};
		// apps often revoke the blob URL right after clicking; keep it alive long enough to read
		const revoke = w.URL.revokeObjectURL.bind(w.URL);
		w.URL.revokeObjectURL = (u) => void setTimeout(() => revoke(u), 60000);
		const click = w.HTMLAnchorElement.prototype.click;
		w.HTMLAnchorElement.prototype.click = function () {
			if (this.download && /^(blob|data):/.test(this.href)) return void grab(this.href, this.download);
			return click.call(this);
		};
		w.document.addEventListener('click', (e) => {
			const a = e.target?.closest?.('a[download]');
			if (a && /^(blob|data):/.test(a.href)) {
				e.preventDefault();
				grab(a.href, a.download);
			}
		}, true);
		if (w.showSaveFilePicker)
			w.showSaveFilePicker = async (o) => {
				const name = o?.suggestedName || 'untitled';
				const parts = [];
				const writable = {
					write: async (d) => void parts.push(d?.type === 'write' ? d.data : d),
					seek: async () => {}, truncate: async () => {}, abort: async () => {},
					close: async () => save(name, true, await new w.Blob(parts).arrayBuffer())
				};
				return { kind: 'file', name, createWritable: async () => writable, getFile: async () => new w.File(parts, name) };
			};
	}

	function isReady() {
		ready = true;
		say('ready', {});
		const want = pending;
		pending = null;
		if (want) open(...want);
	}
	frame.onload = () => {
		if (app.bridge) return;
		booted = false;
		captureSaves();
		isReady();
	};
	addEventListener('message', (e) => {
		if (e.source !== frame.contentWindow || e.origin !== location.origin) return;
		const d = e.data;
		if (typeof d?.type !== 'string' || !d.type.startsWith(`${app.id}:`)) return;
		const kind = d.type.slice(app.id.length + 1);
		if (kind === 'ready') isReady();
		else if (kind === 'save') save(String(d.name ?? 'untitled'), !!d.saveAs, d.bytes);
		else if (kind === 'dirty') say('dirty', { dirty: !!d.dirty });
		else if (kind === 'failed') say('failed', { error: String(d.error ?? 'The app could not start.') });
	});
	window.hubGlue = { open };
	if (cfg.file) pending = [cfg.root || 'me', cfg.file];
	frame.src = cfg.src;
	document.body.append(frame);
}
