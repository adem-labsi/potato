import { json } from '@sveltejs/kit';
import { hub } from '#lib/server/hub.ts';
import { listModels, startFreebuffLogin } from '#lib/server/runners.ts';
import { disconnect } from '#lib/server/connectors.ts';
import { INTERNAL_ACTIONS } from '#lib/server/auth.ts';
import { startClaudeLogin, submitClaudeLoginCode } from '#lib/server/login.ts';
import {
	createProject,
	activeProject,
	gitCheckout,
	gitCommit,
	gitDiff,
	gitLog,
	gitPull,
	gitStatus,
	setActiveProject,
	updateProject
} from '#lib/server/projects.ts';
import type { RequestHandler } from './$types';

/** Agent setup and accounts on external services are shared by everyone: admins only. */
const ADMIN_ACTIONS = new Set([
	'connect', 'claudeLogin', 'claudeLoginCode', 'freebuffLogin', 'apps', 'connectors', 'disconnect',
	'enable', 'model', 'order', 'clearLimit', 'secrets', 'teamMode'
]);

export const POST: RequestHandler = async ({ request, locals }) => {
	const body = await request.json().catch(() => ({}));
	const action = String(body.action ?? '');

	// a running agent: only agent-to-agent messaging, scoped to the user it works for
	if (!locals.user) {
		if (!locals.run || !INTERNAL_ACTIONS.has(action)) return json({ error: 'Sign in first' }, { status: 401 });
		try {
			if (action === 'agents') return json({ agents: hub.listForAgents(locals.run) });
			if (action === 'relay') return json(hub.relay(locals.run, String(body.to ?? ''), String(body.text ?? '')));
			if (action === 'ask') return json(hub.ask(locals.run, body));
			return json(hub.relayResult(locals.run, String(body.job ?? '')));
		} catch (e) {
			return json({ error: e instanceof Error ? e.message : String(e) }, { status: 400 });
		}
	}

	const user = locals.user.username;
	if (ADMIN_ACTIONS.has(action) && locals.user.role !== 'admin')
		return json({ error: 'Only an admin can change agent setup.' }, { status: 403 });

	try {
		switch (action) {
			case 'connect':
				return json(await hub.connect(body.id));
			case 'claudeLogin':
				return json(await startClaudeLogin(body.mode === 'console' ? 'console' : 'claudeai'));
			case 'claudeLoginCode':
				return json(await submitClaudeLoginCode(String(body.code ?? '')));
			case 'freebuffLogin':
				return json(await startFreebuffLogin(hub.env()));
			case 'models':
				return json({ models: await listModels(hub.agent(body.id).kind, hub.env()) });
			case 'apps':
				// shared by every agent: one list for the whole hub
				hub.setApps(Array.isArray(body.apps) ? body.apps : []);
				break;
			case 'connectors':
				// shared by every agent: one list for the whole hub
				hub.setConnectors(Array.isArray(body.ids) ? body.ids : []);
				break;
			case 'disconnect':
				disconnect(String(body.id));
				hub.changed();
				break;
			case 'enable':
				hub.setEnabled(body.id, !!body.enabled);
				break;
			case 'model':
				hub.setModel(body.id, String(body.model ?? ''));
				break;
			case 'teamMode':
				hub.setTeamMode(!!body.on);
				break;
			case 'order':
				hub.setOrder(Array.isArray(body.order) ? body.order : []);
				break;
			case 'clearLimit':
				hub.clearLimit(body.id);
				break;
			case 'secrets':
				hub.saveSecrets({ CLAUDE_CODE_OAUTH_TOKEN: body.CLAUDE_CODE_OAUTH_TOKEN, ANTHROPIC_API_KEY: body.ANTHROPIC_API_KEY });
				break;
			case 'stop':
				hub.stop(user, String(body.id));
				break;
			case 'reset':
				hub.resetChat(user, String(body.id));
				break;
			case 'answer':
				hub.answer(user, String(body.id), String(body.messageId ?? ''), body.answers).catch((e) => console.error('answer failed:', e));
				break;
			case 'send': {
				const text = String(body.text ?? '').trim();
				// the chat belongs to the project the user has selected
				const project = activeProject(user);
				if (!project) return json({ error: 'Select a project first' }, { status: 409 });
				if (body.projectId && body.projectId !== project.id)
					return json({ error: 'The selected project changed. Check the project at the top and send again.' }, { status: 409 });
				const files = await hub.attachments(user, body.files, project.id);
				if (!text && !files.length) return json({ error: 'Empty message' }, { status: 400 });
				const id = hub.activeId();
				if (!id) return json({ error: 'No available agent: an admin must enable and connect one, or wait for limits to reset.' }, { status: 409 });
				if (hub.isBusy(user, project.id, id)) return json({ error: `${hub.data.agents[id].name} is still answering you.` }, { status: 409 });
				// runs in the background; progress arrives over /api/events
				hub.send(user, text || 'See the attached files.', files, project.id).catch((e) => console.error('send failed:', e));
				return json({ ok: true, agentId: id });
			}
			// ------------------------------------------------------------ project sandboxes
			case 'projectCreate': {
				const project = await createProject(user, {
					name: String(body.name ?? ''),
					description: String(body.description ?? ''),
					repoUrl: String(body.repoUrl ?? ''),
					branch: String(body.branch ?? '')
				});
				setActiveProject(user, project.id);
				hub.refreshProjects(user);
				return json({ project, state: hub.snapshot(user) });
			}
			case 'projectRename': {
				const project = updateProject(user, String(body.id ?? ''), { name: body.name, description: body.description });
				hub.refreshProjects(user);
				return json({ project });
			}
			case 'projectSetActive':
				hub.setActiveProject(user, body.id ? String(body.id) : null);
				// the page moves on right away, without waiting for the live update
				return json({ ok: true, state: hub.snapshot(user) });
			case 'projectDelete': {
				await hub.deleteProject(user, String(body.id ?? ''));
				return json({ ok: true });
			}
			case 'projectStatus':
				return json({ status: await gitStatus(user, String(body.id ?? '')) });
			case 'projectLog':
				return json({ commits: await gitLog(user, String(body.id ?? '')) });
			case 'projectDiff':
				return json(await gitDiff(user, String(body.id ?? ''), !!body.staged));
			case 'projectCommit': {
				const r = await gitCommit(user, String(body.id ?? ''), String(body.message ?? ''));
				hub.refreshProjects(user);
				return json(r);
			}
			case 'projectCheckout': {
				const r = await gitCheckout(user, String(body.id ?? ''), String(body.branch ?? ''), !!body.create);
				hub.refreshProjects(user);
				return json(r);
			}
			case 'projectPull': {
				const r = await gitPull(user, String(body.id ?? ''));
				hub.refreshProjects(user);
				return json(r);
			}
			default:
				return json({ error: 'Unknown action' }, { status: 400 });
		}
		return json({ ok: true });
	} catch (e) {
		return json({ error: e instanceof Error ? e.message : String(e) }, { status: 400 });
	}
};
