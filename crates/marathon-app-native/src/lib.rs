//! The app runner's Rust half: `Marathon.Platform`'s clients of the shell's
//! services, on one I/O thread, never blocking the app's GUI thread but
//! where QML asks for an answer at once.

#![allow(
    clippy::unnecessary_box_returns,
    reason = "cxx-qt's generated constructors return a Box"
)]
#![allow(
    clippy::unused_self,
    reason = "invokables and setters are the QObject's methods, however little of it they read"
)]

#[macro_use]
extern crate marathon_rt;

pub mod adblock;
pub mod alarms;
pub mod android;
pub mod apps;
pub mod audio;
pub mod bluetooth;
pub mod calendar;
pub mod camera;
mod confine;
pub mod contacts;
pub mod dav;
pub mod display;
pub mod files;
pub mod haptics;
pub mod history;
pub mod keel;
pub mod lifecycle;
pub mod location;
pub mod mail;
pub mod maps;
pub mod media;
pub mod modem;
pub mod mpris;
pub mod music;
pub mod navigation;
pub mod network;
pub mod notifications;
pub mod performance;
pub mod permissions;
pub mod pilot;
pub mod portal_permissions;
pub mod power;
mod rt;
pub mod runner;
pub mod security;
pub mod sensors;
pub mod settings;
pub mod settings_app;
mod shell;
pub mod sms;
pub mod store;
pub mod stores;
pub mod telephony;
pub mod terminal;
pub mod updates;
use marathon_qt as variant;
pub mod wallpapers;
pub mod world_clock;
