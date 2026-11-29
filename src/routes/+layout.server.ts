import { hub } from '#lib/server/hub.ts';
import { appStatus } from '#lib/server/artcraft.ts';
import type { LayoutServerLoad } from './$types';

export const load: LayoutServerLoad = ({ locals }) => {
	// nothing about agents, chats or files before sign-in
	if (!locals.user) return { state: null, apps: [] };
	return { state: structuredClone(hub.snapshot(locals.user.username)), apps: appStatus() };
};
