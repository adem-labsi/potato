import { hub, type Envelope } from '#lib/server/hub.ts';
import type { HubEvent } from '#lib/types.ts';
import type { RequestHandler } from './$types';

/** Live updates for the signed-in user: their own chats plus global agent status. */
export const GET: RequestHandler = ({ request, locals }) => {
	const user = locals.user!.username;
	let cleanup = () => {};
	const stream = new ReadableStream({
		start(controller) {
			const enc = new TextEncoder();
			const write = (ev: HubEvent) => {
				try {
					controller.enqueue(enc.encode(`data: ${JSON.stringify(ev)}\n\n`));
				} catch {
					cleanup();
				}
			};
			// coalesce bursts of "changed" into one snapshot
			let pending: ReturnType<typeof setTimeout> | null = null;
			const snapshot = () => {
				if (pending) return;
				pending = setTimeout(() => {
					pending = null;
					write({ type: 'state', state: hub.snapshot(user) });
				}, 60);
			};
			const onEvent = (env: Envelope) => {
				if (env.user && env.user !== user) return;
				if (env.ev.type === 'changed') snapshot();
				else write(env.ev);
			};
			write({ type: 'state', state: hub.snapshot(user) });
			hub.events.on('event', onEvent);
			const ping = setInterval(() => {
				try {
					controller.enqueue(enc.encode(': ping\n\n'));
				} catch {
					cleanup();
				}
			}, 20_000);
			cleanup = () => {
				clearInterval(ping);
				if (pending) clearTimeout(pending);
				hub.events.off('event', onEvent);
			};
			request.signal.addEventListener('abort', () => {
				cleanup();
				try {
					controller.close();
				} catch {}
			});
		},
		cancel() {
			cleanup();
		}
	});
	return new Response(stream, {
		headers: { 'content-type': 'text/event-stream', 'cache-control': 'no-cache', connection: 'keep-alive' }
	});
};
