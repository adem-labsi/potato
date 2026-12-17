import { getContext, setContext } from 'svelte';
import type { AgentState, HubEvent, HubState, Project } from '#lib/types.ts';

const KEY = Symbol('hub');

/** Live hub state for the browser: one SSE connection shared by every page. */
export class HubClient {
	state: HubState = $state() as HubState;
	live = $state(false);
	/** bumps whenever files in the shared space or scratchpads change */
	filesVersion = $state(0);
	notice = $state('');
	/** ticks every second while an agent is working (for elapsed times) */
	now = $state(Date.now());
	/** an app has unsaved changes: ask before switching projects */
	dirty = $state(false);
	private listeners = new Set<(ev: HubEvent) => void>();

	constructor(initial: HubState) {
		this.state = initial;
	}

	get ordered(): AgentState[] {
		return this.state.order.map((id) => this.state.agents[id]).filter(Boolean);
	}

	get active(): AgentState | null {
		return this.state.activeId ? this.state.agents[this.state.activeId] : null;
	}

	get project(): Project | null {
		return this.state.projects.find((p) => p.id === this.state.activeProjectId) ?? null;
	}

	/** The selected project's folder inside the user's folder ('' for the personal files). */
	get projectPath() {
		const p = this.project;
		return p && !p.personal ? `projects/${p.slug}` : '';
	}

	onEvent(fn: (ev: HubEvent) => void) {
		this.listeners.add(fn);
		return () => this.listeners.delete(fn);
	}

	connect() {
		let es: EventSource | null = null;
		let retry: ReturnType<typeof setTimeout>;
		let closed = false;
		const open = () => {
			es = new EventSource('/api/events');
			es.onopen = () => (this.live = true);
			es.onerror = () => {
				this.live = false;
				es?.close();
				if (!closed) retry = setTimeout(open, 2000);
			};
			es.onmessage = (m) => {
				const ev: HubEvent = JSON.parse(m.data);
				if (ev.type === 'state') this.state = ev.state;
				else if (ev.type === 'files') this.filesVersion++;
				else if (ev.type === 'delta') {
					const a = this.state.agents[ev.agentId];
					const msg = a?.messages.find((x) => x.id === ev.messageId);
					if (msg) msg.text += ev.text;
					if (a?.activity && a.activity.phase !== 'writing' && !a.activity.kind)
						a.activity = { ...a.activity, phase: 'writing', label: 'Writing the reply…', stepStartedAt: Date.now() };
				} else if (ev.type === 'step') {
					const a = this.state.agents[ev.agentId];
					const msg = a?.messages.find((x) => x.id === ev.messageId);
					if (msg) {
						const steps = (msg.steps ??= []);
						const i = steps.findIndex((s) => s.id === ev.step.id);
						if (i >= 0) steps[i] = ev.step;
						else steps.push(ev.step);
					}
					if (a) a.activity = ev.activity;
				}
				for (const fn of this.listeners) fn(ev);
			};
		};
		open();
		const tick = setInterval(() => {
			if (Object.values(this.state.agents).some((a) => a.busy || a.activity)) this.now = Date.now();
		}, 1000);
		return () => {
			clearInterval(tick);
			closed = true;
			clearTimeout(retry);
			es?.close();
		};
	}

	/** POST an action; sets `notice` on failure and returns the JSON body. */
	async act(body: Record<string, unknown>) {
		this.notice = '';
		try {
			const res = await fetch('/api/action', {
				method: 'POST',
				headers: { 'content-type': 'application/json' },
				body: JSON.stringify(body)
			});
			const j = await res.json().catch(() => ({}));
			if (!res.ok || j.error) this.notice = j.error || `Request failed (${res.status})`;
			if (j.state) this.state = j.state;
			return j;
		} catch (e) {
			this.notice = 'Network error: the hub is unreachable';
			return { error: String(e) };
		}
	}
}

export const setHub = (h: HubClient) => setContext(KEY, h);
export const useHub = () => getContext<HubClient>(KEY);

export function agentStatus(a: AgentState) {
	if (!a.connected) return { label: 'Not connected', tone: 'off' } as const;
	if (a.limitedUntil && a.limitedUntil > Date.now())
		return { label: `Limited until ${new Date(a.limitedUntil).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}`, tone: 'limit' } as const;
	if (a.busy) return { label: 'Working…', tone: 'busy' } as const;
	if (!a.enabled) return { label: 'Disabled', tone: 'idle' } as const;
	return { label: 'Ready', tone: 'ok' } as const;
}

export const ordinal = (i: number) => (['Master', '2nd', '3rd'][i] ?? `${i + 1}th`);

/** "1m 05s" style duration */
export function elapsed(ms: number) {
	const s = Math.max(0, Math.round(ms / 1000));
	return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${String(s % 60).padStart(2, '0')}s`;
}
