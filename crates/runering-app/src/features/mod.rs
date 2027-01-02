pub mod audio;
pub mod clipboard;
pub mod dictation;
pub mod files;
pub mod images;
pub mod pdf;
pub mod settings;
pub mod studios;
pub mod video;

/// Active floating panel opened from a ring action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivePanel {
    #[default]
    None,
    Clipboard,
    Settings,
    SliceEditor,
    Shelf,
    PinBox,
    ToolParams,
    AiPacks,
    Studio,
}
