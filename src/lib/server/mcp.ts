import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** The built-in Blender MCP server (scripts/blender-mcp.mjs) shared by every agent. */
export function blenderMcp(): { id: string; command: string; args: string[]; roots: { private: string; shared: string } } | null {
	const candidates = [
		join(process.cwd(), 'scripts', 'blender-mcp.mjs'),
		join(dirname(fileURLToPath(import.meta.url)), '..', '..', '..', 'scripts', 'blender-mcp.mjs'),
		'/app/scripts/blender-mcp.mjs',
		'/usr/local/lib/agent-hub/blender-mcp.mjs'
	];
	const script = candidates.find((p) => existsSync(p));
	if (!script) return null;
	return { id: 'blender', command: process.execPath, args: [script], roots: { private: '', shared: '' } };
}
