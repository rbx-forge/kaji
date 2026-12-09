//! Upload a game's images, sounds and models to Roblox, once per content, in
//! batches whose moderation is awaited, and map each file to its asset id.
//!
//! This is the library: no command line, no config file. A caller builds a
//! [`plan::Project`] in code, and the same pieces serve the `rbx-assets`
//! binary and any other tool:
//!
//! - [`engine`]: the upload engine (create, operation, moderation, rename),
//!   on `rbx_core::api::assets`.
//! - [`kind`]: one module per asset kind behind [`kind::AssetKind`]; adding a
//!   kind never touches the engine.
//! - [`plan`]: the one structure the dry run prints and [`sync`] executes.
//! - [`naming`], [`batching`], [`lock`] and [`codegen`]: the pluggable
//!   policies, each a trait with the built-in beside it.
//! - [`asphalt`]: the import adapter, the only place asphalt's formats are
//!   known.
//! - [`local`] and [`scan`]: the Studio-only target and the check that keeps
//!   its ids out of a publish.
//! - [`whois`]: what an id is, from the lock, the files and Roblox.

pub mod asphalt;
pub mod batching;
pub mod codegen;
pub mod engine;
pub mod files;
pub mod kind;
pub mod local;
pub mod lock;
pub mod naming;
pub mod plan;
pub mod refresh;
pub mod rename;
pub mod scan;
pub mod sync;
pub mod whois;

pub use rbx_core::api::assets::{AssetPrivacy, AssetsClient, Creator, ModerationState};
