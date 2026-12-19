//! Icons come from the `lucide-icons` package: its font, and the glyph for each name the UI uses.
use lucide_icons::Icon;
use serde_json::{json, Map, Value};

pub use lucide_icons::LUCIDE_FONT_BYTES as FONT;

pub fn glyphs() -> Value {
    let all = [
        ("alert", Icon::CircleAlert),
        ("arrowup", Icon::ArrowUp),
        ("back", Icon::ArrowLeft),
        ("background", Icon::Layers),
        ("bot", Icon::Bot),
        ("check", Icon::Check),
        ("clock", Icon::Clock),
        ("copy", Icon::Copy),
        ("down", Icon::ChevronDown),
        ("download", Icon::Download),
        ("external", Icon::ExternalLink),
        ("eye", Icon::Eye),
        ("eyeoff", Icon::EyeOff),
        ("file", Icon::File),
        ("film", Icon::Film),
        ("folder", Icon::Folder),
        ("history", Icon::History),
        ("image", Icon::Image),
        ("key", Icon::Key),
        ("left", Icon::ChevronLeft),
        ("login", Icon::LogIn),
        ("minus", Icon::Minus),
        ("music", Icon::Music),
        ("newchat", Icon::SquarePen),
        ("pause", Icon::Pause),
        ("play", Icon::Play),
        ("plug", Icon::Plug),
        ("plus", Icon::Plus),
        ("refresh", Icon::RefreshCw),
        ("right", Icon::ChevronRight),
        ("search", Icon::Search),
        ("send", Icon::Send),
        ("settings", Icon::Settings2),
        ("shield", Icon::Shield),
        ("slash", Icon::Slash),
        ("split", Icon::Columns2),
        ("stop", Icon::Square),
        ("trash", Icon::Trash),
        ("up", Icon::ChevronUp),
        ("upload", Icon::Upload),
        ("user", Icon::User),
        ("x", Icon::X),
    ];
    Value::Object(all.into_iter().map(|(n, i)| (n.to_string(), json!(char::from(i).to_string()))).collect::<Map<_, _>>())
}
