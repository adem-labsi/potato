pub struct Connector {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub site: &'static str,
    pub purpose: &'static str,
}

/// Remote MCP servers the hub can sign in to.
pub const CONNECTORS: &[Connector] = &[
    Connector {
        id: "openart",
        name: "OpenArt",
        url: "https://mcp.openart.ai/mcp",
        site: "https://openart.ai",
        purpose: "Generate images and videos with OpenArt models; manage your OpenArt projects and library.",
    },
    Connector {
        id: "magnific",
        name: "Magnific",
        url: "https://mcp.magnific.com",
        site: "https://magnific.com",
        purpose: "Generate and edit images, video, audio and 3D; upscale; licensed stock photos, vectors and video.",
    },
];
