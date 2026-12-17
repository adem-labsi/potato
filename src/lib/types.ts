import type { ConnectorStatus } from './connectors.ts';

export type AgentKind = 'claude' | 'opencode' | 'freebuff';

export type StepKind = 'tool' | 'render' | 'relay' | 'write' | 'think' | 'command' | 'thought' | 'ask';

/** One thing an agent did while producing a reply (a thought, a command, a tool call, a message to another agent). */
export interface Step {
	id: string;
	label: string;
	detail?: string;
	kind: StepKind;
	status: 'running' | 'done' | 'error';
	startedAt: number;
	endedAt?: number;
	/** length of the reply's text when this step happened: places it between the paragraphs */
	offset?: number;
	/** the command line, the tool's parameters, or the full thought */
	input?: string;
	/** what the command or tool returned (shortened) */
	output?: string;
}

/** A question an agent asks the user; the answer is sent as the user's next message. */
export interface Question {
	question: string;
	header?: string;
	options: { label: string; description?: string }[];
	/** several options may be picked */
	multi?: boolean;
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
	/** questions the agent asked the user in this turn */
	questions?: Question[];
	/** the questions were answered from the question card */
	answered?: boolean;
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
	/** Shared MCP servers available to every agent: ArtCraft app ids (effective, hub-wide) */
	apps: string[];
	/** Shared remote MCP connectors available to every agent (effective, hub-wide) */
	connectors: string[];
	activity: Activity | null;
}

/** A project sandbox: a git repository folder the agents work in. */
export interface Project {
	id: string;
	name: string;
	/** folder name under users/<user>/projects/ */
	slug: string;
	description: string;
	repoUrl: string;
	branch: string | null;
	createdAt: number;
	updatedAt: number;
	/** not a project folder: the user's chats and files from before projects (no git) */
	personal?: boolean;
}

export interface GitStatus {
	initialized: boolean;
	branch: string | null;
	upstream: string | null;
	ahead: number;
	behind: number;
	clean: boolean;
	files: { path: string; status: string }[];
}

export interface GitCommit {
	hash: string;
	author: string;
	date: string;
	subject: string;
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
	/** this user's project sandboxes */
	projects: Project[];
	activeProjectId: string | null;
	/** shared skills bundled with the hub (available to every agent) */
	skills: string[];
	/** shared MCP servers (Blender + ArtCraft apps) and connectors, hub-wide */
	shared: { apps: string[]; connectors: string[]; blender: boolean };
}

export type HubEvent =
	| { type: 'state'; state: HubState }
	| { type: 'delta'; agentId: string; messageId: string; text: string }
	| { type: 'step'; agentId: string; messageId: string; step: Step; activity: Activity | null }
	| { type: 'files' };
