pub mod git_auth;
pub mod git_clone;
pub mod git_operations;
pub mod git_transport;
pub mod git_url;
pub mod output_manager;
pub mod spinner;
pub mod ssh_config;
pub mod summary;

pub use git_clone::{clone_with_auth, fetch_origin};
pub use git_operations::{
    clone_progress, clone_progress_text, create_default_worktree, detect_default_branch,
    parse_depth_arg, refetch_shallow, CloneGuard,
};
pub use git_transport::{set_protocol_override, GitProtocol};
pub use output_manager::{JobStatus, OutputManager, ProgressIndicator, ProjectOutput};
pub use spinner::{format_bytes, format_duration, Spinner};
pub use summary::{output_detail, print_summary, Outcome, SummaryRow};

/// Render a relative path as a portable identifier: always `/`-separated, so a
/// string written into config or a provenance file on Windows still resolves
/// and compares equal on unix. `Path::join` accepts `/` on Windows, so readers
/// need no matching change.
///
/// No-op on unix, where `\` is a legal filename character and must be kept.
pub fn portable_path(path: &std::path::Path) -> String {
    path.to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}
