pub mod app {
    pub mod commands;
    pub mod files;
    pub mod hosting;
    pub mod joining;
    pub mod snapshot;
    pub mod state;
    pub mod update;
}
pub mod discovery {
    pub mod beacon;
    pub mod hosts;
    pub mod socket;
}
pub mod files {
    pub mod change;
    pub mod error;
    pub mod guard;
    pub mod list;
    pub mod names;
    pub mod recycle;
}
pub mod guest {
    pub mod client;
    pub mod join;
}
pub mod host {
    pub mod access;
    pub mod answer;
    pub mod control;
    pub mod guests;
    pub mod requests;
    pub mod server;
    pub mod watch;
}
pub mod link {
    pub mod code;
    pub mod error;
    pub mod frame;
    pub mod identity;
    pub mod limits;
    pub mod message;
    pub mod person;
    pub mod verifier;
}
pub mod platform {
    pub mod com;
    pub mod folders;
    pub mod network;
    pub mod path;
}
pub mod storage {
    pub mod settings;
}
pub mod transfer {
    pub mod broken;
    pub mod download;
    pub mod info;
    pub mod meter;
    pub mod place;
    pub mod queue;
    pub mod receive;
    pub mod send;
    pub mod serve;
    pub mod task;
    pub mod tree;
    pub mod upload;
}

pub const PORT: u16 = 26517;

pub fn run() {
    app::commands::builder().run(tauri::generate_context!()).expect("ShareFolder could not start");
}
