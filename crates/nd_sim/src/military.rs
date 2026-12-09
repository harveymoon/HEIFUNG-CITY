//! [r34-offroad] The military base (data). See `world/military.rs`.

use serde::{Deserialize, Serialize};

/// The city's military base, if one is placed.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Military {}
