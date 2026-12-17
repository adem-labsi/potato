/** The ArtCraft apps bundled in the container (see artcraft/releases.txt). Shared by server and UI. */
export interface ArtApp {
	id: string;
	name: string;
	/** what agents and people use it for */
	purpose: string;
	/** has a WebAssembly build the user can open in the browser */
	web: boolean;
	/** web build speaks the `?host=parent` postMessage bridge (open/save through the hub); the other
	 * web builds are handed files as a drop on their canvas, and their downloads are caught as saves */
	bridge: boolean;
	/** file extensions it opens (lower-case, no dot) */
	opens: string[];
	/** extra `mcp` flags after the automation roots */
	mcpExtra?: string[];
	/** this CLI's headless MCP takes --automation-read-root / --automation-write-root */
	roots: boolean;
	/** …and accepts each of them more than once */
	multiRoot?: boolean;
	group: 'Documents' | 'Video & audio' | 'Design & images';
}

export interface AppStatus extends ArtApp {
	installed: boolean;
	webInstalled: boolean;
	version: string | null;
	/** URL of the app's own icon (from its web build), if any */
	icon: string | null;
}

export const ARTCRAFT_APPS: ArtApp[] = [
	{
		id: 'wordcraft', name: 'WordCraft', group: 'Documents', web: true, bridge: true, roots: true,
		purpose: 'Word processor: write and format documents (.docx, .odt, .rtf, .md), export PDF.',
		opens: ['docx', 'doc', 'dotx', 'odt', 'rtf', 'md', 'txt', 'html']
	},
	{
		id: 'gridcraft', name: 'GridCraft', group: 'Documents', web: true, bridge: true, roots: false,
		purpose: 'Spreadsheets: tables, formulas, charts (.xlsx, .csv, .ods).',
		opens: ['xlsx', 'xlsm', 'xls', 'csv', 'tsv', 'ods']
	},
	{
		id: 'deckcraft', name: 'DeckCraft', group: 'Documents', web: true, bridge: true, roots: true, multiRoot: true,
		purpose: 'Presentations and slide decks (.pptx), export PDF.',
		opens: ['pptx', 'potx', 'ppsx', 'odp', 'deckcraft']
	},
	{
		id: 'pdfcraft', name: 'PdfCraft', group: 'Documents', web: true, bridge: true, roots: true,
		purpose: 'PDF editing: pages, text, forms, comments, OCR, redaction, combine/split.',
		opens: ['pdf'], mcpExtra: ['--compact']
	},
	{
		id: 'filmcraft', name: 'FilmCraft', group: 'Video & audio', web: true, bridge: true, roots: false,
		purpose: 'Video editing: timeline, cuts, color, titles, sound; export MP4 and more.',
		opens: ['fcproj', 'mp4', 'mov', 'mkv', 'webm', 'm4v', 'avi', 'mp3', 'wav', 'm4a', 'aac', 'flac', 'png', 'jpg', 'jpeg', 'webp']
	},
	{
		id: 'effectcraft', name: 'EffectCraft', group: 'Video & audio', web: true, bridge: false, roots: true, multiRoot: true,
		purpose: 'Motion graphics and compositing: animated titles, keyframes, effects; render video.',
		opens: ['ecproj', 'mp4', 'mov', 'webm', 'png', 'jpg', 'jpeg', 'svg'], mcpExtra: ['--autosave']
	},
	{
		id: 'soundcraft', name: 'SoundCraft', group: 'Video & audio', web: true, bridge: false, roots: true, multiRoot: true,
		purpose: 'Audio workstation: record, edit and mix tracks, bounce WAV/MP3.',
		opens: ['scraft', 'wav', 'mp3', 'flac', 'ogg', 'm4a', 'aac', 'aif', 'aiff']
	},
	{
		id: 'designcraft', name: 'DesignCraft', group: 'Design & images', web: true, bridge: false, roots: true, multiRoot: true,
		purpose: 'Page layout and print design: brochures, posters, magazines; export PDF.',
		opens: ['designcraft', 'idml', 'indd', 'pdf']
	},
	{
		id: 'figcraft', name: 'FigCraft', group: 'Design & images', web: true, bridge: true, roots: true, multiRoot: true,
		purpose: 'Interface design and whiteboards: frames, components, prototypes.',
		opens: ['fig', 'figcraft', 'sketch', 'penpot', 'svg']
	},
	{
		id: 'photocraft', name: 'PhotoCraft', group: 'Design & images', web: true, bridge: false, roots: true,
		purpose: 'Image editing: layers, masks, type, PSD files.',
		opens: ['pcraft', 'psd', 'psb', 'png', 'jpg', 'jpeg', 'webp', 'gif', 'bmp', 'tif', 'tiff', 'exr', 'tga']
	},
	{
		id: 'vectorcraft', name: 'VectorCraft', group: 'Design & images', web: true, bridge: false, roots: true, multiRoot: true,
		purpose: 'Vector illustration: SVG, logos, icons.',
		opens: ['svg', 'svgz', 'ai', 'ait', 'eps', 'wmf', 'pdf']
	},
	{
		id: 'anicraft', name: 'AniCraft', group: 'Design & images', web: false, bridge: false, roots: true,
		purpose: '2D animation: frame-by-frame and tweened animation, export WebP/video. (No browser build: agents only.)',
		opens: []
	}
];

export const appById = (id: string) => ARTCRAFT_APPS.find((a) => a.id === id);

/** The app a file type opens in by default (others that can open it come after it). */
const PRIMARY: Record<string, string> = Object.fromEntries(
	Object.entries({
		wordcraft: 'docx doc dotx odt rtf md txt html',
		gridcraft: 'xlsx xlsm xls csv tsv ods',
		deckcraft: 'pptx potx ppsx odp deckcraft',
		pdfcraft: 'pdf',
		filmcraft: 'fcproj mp4 mov mkv webm m4v avi',
		effectcraft: 'ecproj',
		soundcraft: 'scraft wav mp3 flac ogg m4a aac aif aiff',
		designcraft: 'designcraft idml indd',
		figcraft: 'fig figcraft sketch penpot',
		photocraft: 'pcraft psd psb png jpg jpeg webp gif bmp tif tiff exr tga',
		vectorcraft: 'svg svgz ai ait eps wmf'
	}).flatMap(([app, exts]) => exts.split(' ').map((e) => [e, app]))
);

export const extOf = (fileName: string) => (fileName.includes('.') ? fileName.split('.').pop()!.toLowerCase() : '');

/** Web apps that can open this file, the usual one for its type first. */
export function appsFor(fileName: string) {
	const ext = extOf(fileName);
	const primary = PRIMARY[ext];
	return ARTCRAFT_APPS.filter((a) => a.web && a.opens.includes(ext)).sort(
		(a, b) => Number(b.id === primary) - Number(a.id === primary)
	);
}

export const IMAGE_EXT = new Set(['png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'bmp', 'avif']);
export const isImage = (fileName: string) => IMAGE_EXT.has(extOf(fileName));

/** Shared ArtCraft app set: every installed app is available to every agent through MCP. */
export const DEFAULT_APPS: Record<string, string[]> = {
	claude: ARTCRAFT_APPS.map((a) => a.id),
	opencode: ARTCRAFT_APPS.map((a) => a.id),
	freebuff: ARTCRAFT_APPS.map((a) => a.id)
};
