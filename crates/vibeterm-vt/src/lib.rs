mod cell;
mod charset;
mod colours;
mod event;
mod grid;
mod history;
mod keys;
mod modes;
mod mouse;
mod parser;
mod paste;
mod pen;
mod reflow;
mod row;
mod screen;
mod selection;
mod status;
mod terminal;
mod view;
mod width;

pub use vibeterm_image::{Done, Job, PLACEHOLDER};

pub use crate::{
    cell::{Attributes, Cell, Colour, ColourKind, Link, More, Pen, Span, Style, Underline},
    colours::Colours,
    event::{Clipboard, Event, Folder, Notification, Occasion, Progress, Urgency},
    grid::Grid,
    keys::typed,
    modes::{Modes, MouseEncoding, MouseTracking},
    mouse::{Button, MouseAction, MouseEvent, reported},
    parser::Parser,
    paste::{Pasting, laid_bare, pasted},
    row::{Ended, Outcome, Row},
    selection::{By, Edge, Match, Point, Selection},
    status::{Doing, Need, Status},
    terminal::{
        Caret, Copying, Found, Hidden, Leading, LineAloud, LineFound, LinkSeen, MOST_OWN_PATTERNS,
        OwnPattern, OwnPatterns, OwnSeen, PassedOver, PathSeen, Piece, Placement, Reach, Read,
        ScreenAloud, Scroll, SearchOptions, Searching, SeenLines, Settings, Shown, Sought, Spot,
        Step, Terminal, Unfit, WhatToCopy,
    },
    view::{CommandSeen, CursorSeen, CursorShape, Highlight, Reason, RowSeen, View},
};
