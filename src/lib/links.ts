// turn /users/<me>/… and /shared/… paths in messages into links to the hub's files
const PATH_RE = /(\/users\/[a-z0-9_-]+|\/shared)(\/[^\s`'"()<>\]]+\.[A-Za-z0-9]{1,6})/g;

const rawHref = (root: 'me' | 'shared', rel: string) => `/api/files/raw?root=${root}&path=${encodeURIComponent(rel)}`;

export function linkify(text: string, me: string) {
	const out: { t: string; href?: string }[] = [];
	let last = 0;
	for (const m of text.matchAll(PATH_RE)) {
		const own = m[1] === `/users/${me}`;
		if (m[1] !== '/shared' && !own) continue;
		const rel = m[2].slice(1).replace(/[.,;:]+$/, '');
		const end = m.index! + m[1].length + 1 + rel.length;
		if (m.index! > last) out.push({ t: text.slice(last, m.index) });
		out.push({ t: text.slice(m.index, end), href: rawHref(own ? 'me' : 'shared', rel) });
		last = end;
	}
	if (last < text.length) out.push({ t: text.slice(last) });
	return out;
}

/** A link target from a message: web addresses and the user's own files only (never javascript: etc.). */
export function safeHref(href: string, me: string): string | null {
	if (/^(https?:\/\/|mailto:)/i.test(href)) return href;
	let path = href.replace(/^file:\/\//i, '');
	try {
		path = decodeURIComponent(path);
	} catch {
		/* not encoded */
	}
	for (const [prefix, root] of [[`/users/${me}/`, 'me'], ['/shared/', 'shared']] as const)
		if (path.startsWith(prefix)) return rawHref(root, path.slice(prefix.length));
	return null;
}
