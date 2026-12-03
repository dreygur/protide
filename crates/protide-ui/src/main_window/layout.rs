//! What the left rail and the bottom dock can show.

use crate::theme::sizes;

/// The view the left rail puts in the aside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidebarView {
    #[default]
    Collections,
    History,
    Environments,
    ApiExplorer,
}

impl SidebarView {
    pub const ALL: [Self; 4] = [
        Self::Collections,
        Self::History,
        Self::Environments,
        Self::ApiExplorer,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Collections => "Collections",
            Self::History => "History",
            Self::Environments => "Environments",
            Self::ApiExplorer => "API Explorer",
        }
    }

    /// Default aside width for this view.
    pub fn width(self) -> f32 {
        match self {
            Self::Collections => sizes::ASIDE,
            Self::History => sizes::ASIDE_HISTORY,
            Self::Environments => sizes::ASIDE_ENVIRONMENTS,
            Self::ApiExplorer => sizes::ASIDE_API_EXPLORER,
        }
    }
}

/// The tab the bottom dock shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DockTab {
    #[default]
    Console,
    MockServer,
    Runner,
}

impl DockTab {
    pub const ALL: [Self; 3] = [Self::Console, Self::MockServer, Self::Runner];

    pub fn label(self) -> &'static str {
        match self {
            Self::Console => "Console",
            Self::MockServer => "Mock server",
            Self::Runner => "Runner",
        }
    }

    /// Default dock height for this tab.
    pub fn height(self) -> f32 {
        match self {
            Self::Console => sizes::DOCK,
            Self::MockServer => sizes::DOCK_MOCK_SERVER,
            Self::Runner => sizes::DOCK_RUNNER,
        }
    }
}
