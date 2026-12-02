import type { ConnectorStatus } from './connectors.ts';

export type AgentKind = 'claude' | 'opencode';

export type StepKind = 'tool' | 'render' | 'relay' | 'write' | 'think';

/** One thing an agent did while producing a reply (a tool call, a render, a message to another agent). */
export interface Step {
	id: string;
	label: string;
	detail?: string;
	kind: StepKind;
	status: 'running' | 'done' | 'error';
	startedAt: number;
	endedAt?: number;
}

/** A file an agent produced, in the user's private folder (`me`) or the shared space. */
export interface FileRef {
	root: 'me' | 'shared';
	path: string;
	name: string;
	size: number;
	mtime: number;
}

export interface ChatMessage {
	id: string;
	role: 'user' | 'assistant' | 'system' | 'error';
	text: string;
	at: number;
	pending?: boolean;
	/** set when the message came from another agent */
	from?: string;
	/** progress of the run that produced this reply */
	steps?: Step[];
	endedAt?: number;
	/** e.g. "Stopped by you." or a timeout notice */
	note?: string;
	/** files the run created or named */
	files?: FileRef[];
}

/** What an agent is doing right now (null when idle). */
export interface Activity {
	messageId: string;
	startedAt: number;
	phase: 'starting' | 'thinking' | 'working' | 'writing';
	label: string;
	kind: StepKind | null;
	stepStartedAt: number;
}

export interface AgentState {
	id: string;
	kind: AgentKind;
	name: string;
	model: string;
	enabled: boolean;
	connected: boolean;
	connectInfo: string;
	lastCheck: number | null;
	limitedUntil: number | null;
	busy: boolean;
	sessionId: string | null;
	messages: ChatMessage[];
	/** ArtCraft apps this agent may drive through MCP */
	apps: string[];
	/** remote MCP connectors (OpenArt, Magnific) this agent may use */
	connectors: string[];
	activity: Activity | null;
}

export interface HubState {
	agents: Record<string, AgentState>;
	order: string[];
	activeId: string | null;
	hasClaudeToken: boolean;
	connectors: ConnectorStatus[];
	/** every request is split among all available agents, led by the first one */
	teamMode: boolean;
	/** the signed-in user */
	me: { username: string; role: 'admin' | 'user' };
}

export type HubEvent =
	| { type: 'state'; state: HubState }
	| { type: 'delta'; agentId: string; messageId: string; text: string }
	| { type: 'step'; agentId: string; messageId: string; step: Step; activity: Activity | null }
	| { type: 'files' };
