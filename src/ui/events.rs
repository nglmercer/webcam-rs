use crate::config::WindowSize;

#[derive(Debug, Clone)]
pub enum AppEvent {
    ShowWindow,
    HideWindow,
    ToggleCamera,
    SetAlwaysOnTop(bool),
    SetBorderless(bool),
    SelectCamera(usize),
    MoveWindowTop,
    MoveWindowBottom,
    MoveWindowLeft,
    MoveWindowRight,
    MoveWindowTopLeft,
    MoveWindowTopRight,
    MoveWindowBottomLeft,
    MoveWindowBottomRight,
    SetWindowSize(WindowSize),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowPosition {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}
