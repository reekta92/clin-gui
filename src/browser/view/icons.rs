//! Signal icons from the approved workspace mockup.
use gpui::{prelude::*, *};

#[derive(Clone, Copy)]
pub(super) enum Icon {
    Logo,
    Folder,
    Folders,
    Note,
    Search,
    Cmd,
    Down,
    Right,
    Edit,
    Saved,
    Float,
    Dock,
    Max,
    Restore,
    Close,
    Calendar,
    Template,
    Bases,
    Graph,
    Canvas,
    Draw,
    Recovery,
    Settings,
    Layout,
    Refresh,
    Lock,
    Folderopen,
    List,
}

impl Icon {
    pub fn draw(self, color: Hsla) -> Svg {
        let path = match self {
            Self::Logo => {
                r#"<path fill="currentColor" stroke="none" fill-rule="evenodd" d="M12 1 22 6v4l-10-5-7 3.5v7L12 19l10-5v4l-10 5-11-5.5v-11Zm0 7 6.5 3.3v1.4L12 16l-4-2v-4Z"/>"#
            }
            Self::Folder => {
                r#"<path d="M2.5 6q0-2 2-2H10l2 2.5h7.5q2 0 2 2V18q0 2-2 2h-15q-2 0-2-2Z"/><path d="M3 9h18"/>"#
            }
            Self::Folders => {
                r#"<path d="M5 5q0-1.5 1.5-1.5H12L14 6h6q1.5 0 1.5 1.5V15q0 1.5-1.5 1.5H6.5Q5 16.5 5 15ZM2 9v9q0 2 2 2h13"/>"#
            }
            Self::Note => {
                r#"<path d="M5 4q0-2 2-2h7l5 5v13q0 2-2 2H7q-2 0-2-2Z M14 2v6h5M9 12h6m-6 4h5"/>"#
            }
            Self::Search => r#"<circle cx="10.5" cy="10.5" r="7.5"/><path d="m16 16 5 5"/>"#,
            Self::Cmd => {
                r#"<path d="M9 9H6a3 3 0 1 1 3-3v12a3 3 0 1 1-3-3h12a3 3 0 1 1-3 3V6a3 3 0 1 1 3 3Z"/>"#
            }
            Self::Down => r#"<path d="m6 9 6 6 6-6"/>"#,
            Self::Right => r#"<path d="m9 6 6 6-6 6"/>"#,
            Self::Edit => {
                r#"<path d="M11 4H5q-2 0-2 2v13q0 2 2 2h13q2 0 2-2v-6"/><path d="m9 12 10-10 3 3-10 10-4 1Z"/>"#
            }
            Self::Saved => r#"<circle cx="12" cy="12" r="9"/><path d="m8 12 2.8 2.8L16 9"/>"#,
            Self::Float => {
                r#"<rect x="8" y="3" width="13" height="13" rx="2"/><path d="M4 8H3v11q0 2 2 2h11v-1"/>"#
            }
            Self::Dock => {
                r#"<rect x="2" y="4" width="20" height="16" rx="2"/><path d="M10 4v16"/>"#
            }
            Self::Max => r#"<path d="M4 10V4h6m4 0h6v6m0 4v6h-6m-4 0H4v-6"/>"#,
            Self::Restore => r#"<path d="M10 4v6H4m10-6v6h6m-6 10v-6h6M10 20v-6H4"/>"#,
            Self::Close => r#"<path d="m6 6 12 12M6 18 18 6"/>"#,
            Self::Calendar => {
                r#"<rect x="3" y="5" width="18" height="16" rx="2"/><path d="M7 3v4m10-4v4M3 10h18m-14 4h1m3 0h1m3 0h1m-9 3h1m3 0h1"/>"#
            }
            Self::Template => {
                r#"<rect x="4" y="3" width="16" height="18" rx="2" stroke-dasharray="4 3"/><path d="M9 12h6m-3-3v6"/>"#
            }
            Self::Bases => {
                r#"<rect x="3" y="4" width="18" height="16" rx="1.7"/><path d="M3 9h18M3 14.5h18M10 9v11"/>"#
            }
            Self::Graph => {
                r#"<circle cx="6" cy="12" r="3.3"/><circle cx="17" cy="5" r="3"/><circle cx="18" cy="18.5" r="3"/><path d="m9 10 5.3-3.4M9 13.5l6.5 3.5"/>"#
            }
            Self::Canvas => {
                r#"<rect x="2" y="4" width="8" height="6" rx="1.3"/><rect x="14" y="14" width="8" height="6" rx="1.3"/><path d="M10 7h5q3 0 3 3v4M6 10v6q0 1 1 1h2"/>"#
            }
            Self::Draw => {
                r#"<path d="m3 20 3-11 10-4 4 4-4 10-12 2ZM14 4l3-2 5 5-2 3M5 20l5-5"/><circle cx="12" cy="13" r="2.5"/>"#
            }
            Self::Recovery => r#"<path d="M3 5v5h5m-5 0a9 9 0 1 1 2 8M12 7v5l3 2"/>"#,
            Self::Settings => {
                r#"<path d="M3 7h4m4 0h10M3 17h10m4 0h4"/><circle cx="9" cy="7" r="2.5"/><circle cx="15" cy="17" r="2.5"/>"#
            }
            Self::Layout => {
                r#"<rect x="2.5" y="3.5" width="19" height="17" rx="2"/><path d="M10 4v16M3 12h7"/>"#
            }
            Self::Refresh => {
                r#"<path d="M21 5v6h-6M3 19v-6h6M4 9a8.6 8.6 0 0 1 16-1l1 3M3 13l1 3a8.6 8.6 0 0 0 16-1"/>"#
            }
            Self::Lock => {
                r#"<rect x="5" y="10" width="14" height="11" rx="2"/><path d="M8 10V7a4 4 0 1 1 8 0v3M12 14v3"/>"#
            }
            Self::Folderopen => {
                r#"<path d="M2 18V6q0-2 2-2h6l2 2.5h6q2 0 2 2M2 19l3-9h17l-3 10H3Z"/>"#
            }
            Self::List => r#"<path d="M8 6h13M8 12h13M8 18h13M3 6h.3M3 12h.3M3 18h.3"/>"#,
        };
        let data = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">{path}</svg>"#
        );
        svg()
            .text_color(color)
            .data(data.as_bytes())
            .flex_none()
            .size(px(16.))
    }
}
