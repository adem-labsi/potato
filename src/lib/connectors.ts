/** Remote MCP servers the hub can sign in to (shared by server and UI). */
export interface Connector {
	id: string;
	name: string;
	url: string;
	purpose: string;
	site: string;
}

export interface ConnectorStatus extends Connector {
	connected: boolean;
	connectedAt: number | null;
}

export const CONNECTORS: Connector[] = [
	{
		id: 'openart',
		name: 'OpenArt',
		url: 'https://mcp.openart.ai/mcp',
		site: 'https://openart.ai',
		purpose: 'Generate images and videos with OpenArt models; manage your OpenArt projects and library.'
	},
	{
		id: 'magnific',
		name: 'Magnific',
		url: 'https://mcp.magnific.com',
		site: 'https://magnific.com',
		purpose: 'Generate and edit images, video, audio and 3D; upscale; licensed stock photos, vectors and video.'
	}
];
