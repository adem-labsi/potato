import { getContext, setContext } from 'svelte';

/** One file waiting for, or in, upload. */
export interface UploadItem {
	id: number;
	name: string;
	/** destination path inside the root */
	path: string;
	root: 'me' | 'shared';
	/** project it goes to, so it finishes after switching to another one */
	project: string;
	size: number;
	loaded: number;
	status: 'queued' | 'uploading' | 'done' | 'error' | 'canceled';
	error?: string;
	file: File;
	xhr?: XMLHttpRequest;
}

const KEY = Symbol('uploads');
const CONCURRENCY = 3;

/**
 * App-wide upload queue: uploads run in the background (a few at a time) and keep going while
 * the user navigates, chats or browses; XHR gives per-file progress.
 */
export class UploadQueue {
	items: UploadItem[] = $state([]);
	private seq = 0;
	private active = 0;
	/** called after each finished upload (e.g. to refresh a file list) */
	onUploaded: ((item: UploadItem) => void) | null = null;

	get pending() {
		return this.items.filter((i) => i.status === 'queued' || i.status === 'uploading');
	}
	get totals() {
		const live = this.items.filter((i) => i.status !== 'canceled');
		const size = live.reduce((s, i) => s + i.size, 0);
		const loaded = live.reduce((s, i) => s + (i.status === 'done' ? i.size : i.loaded), 0);
		return {
			count: live.length,
			done: live.filter((i) => i.status === 'done').length,
			failed: live.filter((i) => i.status === 'error').length,
			size,
			loaded,
			percent: size ? Math.round((loaded / size) * 100) : 100
		};
	}

	/** Queue files; `rel` is each file's path relative to `dir` (keeps dropped folder trees). */
	add(files: { file: File; rel: string }[], root: 'me' | 'shared', dir = '', project = '') {
		for (const { file, rel } of files) {
			const path = (dir ? `${dir}/` : '') + rel.replace(/^\/+/, '');
			this.items.push({ id: ++this.seq, name: rel, path, root, project, size: file.size, loaded: 0, status: 'queued', file });
		}
		this.pump();
	}

	private pump() {
		while (this.active < CONCURRENCY) {
			const next = this.items.find((i) => i.status === 'queued');
			if (!next) return;
			this.start(next);
		}
	}

	private start(item: UploadItem) {
		this.active++;
		item.status = 'uploading';
		const xhr = new XMLHttpRequest();
		item.xhr = xhr;
		xhr.open('PUT', `/api/files/raw?root=${item.root}&project=${item.project}&path=${encodeURIComponent(item.path)}`);
		xhr.upload.onprogress = (e) => {
			if (e.lengthComputable) item.loaded = e.loaded;
		};
		const finish = (status: UploadItem['status'], error?: string) => {
			if (item.status !== 'uploading') return;
			item.status = status;
			item.error = error;
			item.xhr = undefined;
			if (status === 'done') {
				item.loaded = item.size;
				this.onUploaded?.(item);
			}
			this.active--;
			this.pump();
		};
		xhr.onload = () => {
			let msg = '';
			try {
				msg = JSON.parse(xhr.responseText)?.error ?? JSON.parse(xhr.responseText)?.message ?? '';
			} catch {
				/* not JSON */
			}
			if (xhr.status >= 200 && xhr.status < 300) finish('done');
			else finish('error', msg || `HTTP ${xhr.status}`);
		};
		xhr.onerror = () => finish('error', 'Network error');
		xhr.onabort = () => finish('canceled');
		xhr.send(item.file);
	}

	cancel(id: number) {
		const it = this.items.find((i) => i.id === id);
		if (!it) return;
		if (it.status === 'uploading') it.xhr?.abort();
		else if (it.status === 'queued') it.status = 'canceled';
	}
	cancelAll() {
		for (const it of this.items) this.cancel(it.id);
	}
	retry(id: number) {
		const it = this.items.find((i) => i.id === id);
		if (!it || (it.status !== 'error' && it.status !== 'canceled')) return;
		it.status = 'queued';
		it.loaded = 0;
		it.error = undefined;
		this.pump();
	}
	clearFinished() {
		this.items = this.items.filter((i) => i.status === 'queued' || i.status === 'uploading');
	}
}

export const setUploads = (q: UploadQueue) => setContext(KEY, q);
export const useUploads = () => getContext<UploadQueue>(KEY);

/** Files from an <input type=file> (folder pickers fill webkitRelativePath). */
export const fromFileList = (list: FileList) =>
	Array.from(list).map((file) => ({ file, rel: (file as File & { webkitRelativePath?: string }).webkitRelativePath || file.name }));

/** Files from a drop, walking dropped folders recursively. */
export async function fromDataTransfer(dt: DataTransfer) {
	const out: { file: File; rel: string }[] = [];
	const walk = async (entry: FileSystemEntry, prefix: string): Promise<void> => {
		if (entry.isFile) out.push({ file: await new Promise<File>((r, j) => (entry as FileSystemFileEntry).file(r, j)), rel: prefix + entry.name });
		else if (entry.isDirectory) {
			const reader = (entry as FileSystemDirectoryEntry).createReader();
			for (;;) {
				const batch = await new Promise<FileSystemEntry[]>((r, j) => reader.readEntries(r, j));
				if (!batch.length) break;
				for (const child of batch) await walk(child, `${prefix}${entry.name}/`);
			}
		}
	};
	const entries = Array.from(dt.items)
		.map((i) => i.webkitGetAsEntry?.())
		.filter((e): e is FileSystemEntry => !!e);
	if (!entries.length) return fromFileList(dt.files);
	for (const e of entries) await walk(e, '');
	return out;
}
