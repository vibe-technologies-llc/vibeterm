#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum NamedPointer {
    Default,
    ContextMenu,
    Help,
    Pointer,
    Progress,
    Wait,
    Cell,
    Crosshair,
    Text,
    VerticalText,
    Alias,
    Copy,
    Move,
    NoDrop,
    NotAllowed,
    Grab,
    Grabbing,
    EResize,
    NResize,
    NeResize,
    NwResize,
    SResize,
    SeResize,
    SwResize,
    WResize,
    EwResize,
    NsResize,
    NeswResize,
    NwseResize,
    ColResize,
    RowResize,
    AllScroll,
    ZoomIn,
    ZoomOut,
}

impl NamedPointer {
    pub const ALL: [Self; 34] = [
        Self::Default,
        Self::ContextMenu,
        Self::Help,
        Self::Pointer,
        Self::Progress,
        Self::Wait,
        Self::Cell,
        Self::Crosshair,
        Self::Text,
        Self::VerticalText,
        Self::Alias,
        Self::Copy,
        Self::Move,
        Self::NoDrop,
        Self::NotAllowed,
        Self::Grab,
        Self::Grabbing,
        Self::EResize,
        Self::NResize,
        Self::NeResize,
        Self::NwResize,
        Self::SResize,
        Self::SeResize,
        Self::SwResize,
        Self::WResize,
        Self::EwResize,
        Self::NsResize,
        Self::NeswResize,
        Self::NwseResize,
        Self::ColResize,
        Self::RowResize,
        Self::AllScroll,
        Self::ZoomIn,
        Self::ZoomOut,
    ];

    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "default" | "left_ptr" | "arrow" => Self::Default,
            "context-menu" => Self::ContextMenu,
            "help" | "question_arrow" | "whats_this" | "left_ptr_help" => Self::Help,
            "pointer" | "hand" | "hand2" | "pointing_hand" => Self::Pointer,
            "progress" | "left_ptr_watch" | "half-busy" => Self::Progress,
            "wait" | "watch" | "clock" => Self::Wait,
            "cell" | "plus" | "cross" => Self::Cell,
            "crosshair" | "tcross" => Self::Crosshair,
            "text" | "xterm" | "ibeam" | "beam" => Self::Text,
            "vertical-text" => Self::VerticalText,
            "alias" | "dnd-link" | "link" => Self::Alias,
            "copy" | "dnd-copy" => Self::Copy,
            "move" | "dnd-move" | "fleur" | "pointer-move" => Self::Move,
            "no-drop" | "dnd-no-drop" => Self::NoDrop,
            "not-allowed" | "forbidden" | "crossed_circle" => Self::NotAllowed,
            "grab" | "openhand" | "hand1" => Self::Grab,
            "grabbing" | "closedhand" | "dnd-none" => Self::Grabbing,
            "e-resize" | "right_side" => Self::EResize,
            "n-resize" | "top_side" => Self::NResize,
            "ne-resize" | "top_right_corner" => Self::NeResize,
            "nw-resize" | "top_left_corner" => Self::NwResize,
            "s-resize" | "bottom_side" => Self::SResize,
            "se-resize" | "bottom_right_corner" => Self::SeResize,
            "sw-resize" | "bottom_left_corner" => Self::SwResize,
            "w-resize" | "left_side" => Self::WResize,
            "ew-resize" | "sb_h_double_arrow" | "h_double_arrow" => Self::EwResize,
            "ns-resize" | "sb_v_double_arrow" | "v_double_arrow" => Self::NsResize,
            "nesw-resize" | "fd_double_arrow" | "size_bdiag" | "size-bdiag" => Self::NeswResize,
            "nwse-resize" | "bd_double_arrow" | "size_fdiag" | "size-fdiag" => Self::NwseResize,
            "col-resize" | "split_h" => Self::ColResize,
            "row-resize" | "split_v" => Self::RowResize,
            "all-scroll" => Self::AllScroll,
            "zoom-in" | "zoom_in" => Self::ZoomIn,
            "zoom-out" | "zoom_out" => Self::ZoomOut,
            _ => return None,
        })
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::ContextMenu => "context-menu",
            Self::Help => "help",
            Self::Pointer => "pointer",
            Self::Progress => "progress",
            Self::Wait => "wait",
            Self::Cell => "cell",
            Self::Crosshair => "crosshair",
            Self::Text => "text",
            Self::VerticalText => "vertical-text",
            Self::Alias => "alias",
            Self::Copy => "copy",
            Self::Move => "move",
            Self::NoDrop => "no-drop",
            Self::NotAllowed => "not-allowed",
            Self::Grab => "grab",
            Self::Grabbing => "grabbing",
            Self::EResize => "e-resize",
            Self::NResize => "n-resize",
            Self::NeResize => "ne-resize",
            Self::NwResize => "nw-resize",
            Self::SResize => "s-resize",
            Self::SeResize => "se-resize",
            Self::SwResize => "sw-resize",
            Self::WResize => "w-resize",
            Self::EwResize => "ew-resize",
            Self::NsResize => "ns-resize",
            Self::NeswResize => "nesw-resize",
            Self::NwseResize => "nwse-resize",
            Self::ColResize => "col-resize",
            Self::RowResize => "row-resize",
            Self::AllScroll => "all-scroll",
            Self::ZoomIn => "zoom-in",
            Self::ZoomOut => "zoom-out",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NamedPointer;

    #[test]
    fn every_pointer_shape_round_trips_through_its_css_name() {
        for pointer in NamedPointer::ALL {
            assert_eq!(NamedPointer::named(pointer.name()), Some(pointer));
        }
    }

    #[test]
    fn legacy_x11_pointer_names_map_to_their_css_shapes() {
        for (alias, expected) in [
            ("left_ptr", NamedPointer::Default),
            ("xterm", NamedPointer::Text),
            ("hand", NamedPointer::Pointer),
            ("hand2", NamedPointer::Pointer),
            ("watch", NamedPointer::Wait),
            ("fleur", NamedPointer::Move),
            ("openhand", NamedPointer::Grab),
            ("closedhand", NamedPointer::Grabbing),
        ] {
            assert_eq!(NamedPointer::named(alias), Some(expected), "{alias}");
        }

        assert_eq!(NamedPointer::named(""), None);
        assert_eq!(NamedPointer::named("no-such-shape"), None);
    }
}
