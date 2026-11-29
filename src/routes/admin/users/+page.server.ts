import { fail } from '@sveltejs/kit';
import { createUser, deleteUser, listUsers, setPassword, setRole, type Role } from '#lib/server/users.ts';
import { hub } from '#lib/server/hub.ts';
import { folderSize } from '#lib/server/files.ts';
import type { Actions, PageServerLoad } from './$types';

export const load: PageServerLoad = async () => ({
	users: await Promise.all(
		listUsers().map(async (u) => ({ ...u, messages: hub.chatStats(u.username), storage: await folderSize(u.username) }))
	)
});

const role = (v: FormDataEntryValue | null): Role => (v === 'admin' ? 'admin' : 'user');
const run = async (fn: () => void, ok: string) => {
	try {
		fn();
		return { ok };
	} catch (e) {
		return fail(400, { error: e instanceof Error ? e.message : String(e) });
	}
};

export const actions: Actions = {
	create: async ({ request }) => {
		const f = await request.formData();
		const name = String(f.get('username') ?? '');
		return run(() => createUser(name, String(f.get('password') ?? ''), role(f.get('role'))), `Created ${name.trim().toLowerCase()}.`);
	},
	password: async ({ request }) => {
		const f = await request.formData();
		const name = String(f.get('username') ?? '');
		return run(() => setPassword(name, String(f.get('password') ?? '')), `Password changed for ${name}; their other sessions were signed out.`);
	},
	role: async ({ request, locals }) => {
		const f = await request.formData();
		const name = String(f.get('username') ?? '');
		if (name === locals.user!.username) return fail(400, { error: 'You can’t change your own role.' });
		return run(() => setRole(name, role(f.get('role'))), `${name} is now ${role(f.get('role'))}.`);
	},
	delete: async ({ request, locals }) => {
		const f = await request.formData();
		const name = String(f.get('username') ?? '');
		if (name === locals.user!.username) return fail(400, { error: 'You can’t delete your own account.' });
		return run(() => {
			deleteUser(name);
			hub.forgetUser(name);
		}, `Deleted ${name}. Their files stay in /users/${name} (visible to admins).`);
	}
};
