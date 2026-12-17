// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	namespace App {
		interface Locals {
			/** signed-in user, or null */
			user: { username: string; role: 'admin' | 'user'; createdAt: number } | null;
			/** a running agent calling back with its per-run token */
			run: import('#lib/server/hub.ts').RunContext | null;
		}
	}
}

export {};
