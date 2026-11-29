pub mod app;
pub mod boot;
pub mod consultation;
pub mod context;
pub mod identity;
pub mod project;
pub mod reactions;
pub mod sandbox;
pub mod scheduled_run;
pub mod trigger_run;
pub mod side_chat;
pub mod user;
pub mod worker;
pub mod woken;

pub fn init_workspace(path: String) {
    let path_buf = std::path::PathBuf::from(&path);
    if !path_buf.exists() {
        let _ = std::fs::create_dir_all(path_buf);
    }
}
