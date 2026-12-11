pub mod descriptor;
pub mod files;
pub mod focus;
pub mod focus_edit;
pub mod focus_loc;
pub mod project;
pub mod project_file;
pub mod steam;

pub use files::list_files;
pub use focus::{find_focus_files, list_focus_tags, parse_focus_tree, FocusTree};
pub use pdx_core::{Diagnostic, Severity};
pub use project::{scan_project, Inventory, ProjectInfo};

/// Validates a project file by extension (`.yml`/`.yaml` vs PDX script).
pub fn validate_file(relative_path: &str, content: &str) -> Vec<Diagnostic> {
    pdx_core::validate_file(relative_path, content)
}
