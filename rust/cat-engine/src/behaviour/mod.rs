//! Port of `www/engine/{controller,clips,pose}.js`, `www/pet-social.js` and the yarn, roaming, follow and drag logic of
//! `www/pet-app.js` (behaviour lane, phase 3). f64 throughout; one seeded mulberry32 replaces every `Math.random`.

pub mod chan;
pub mod clips;
pub mod rng;
pub mod controller;
pub mod shake;
pub mod app;
pub mod host;
pub mod roam;
pub mod social;
pub mod story;
pub mod sound;
pub mod types;
pub mod yarn;
