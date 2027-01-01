//! Every Story number, once (plans/story-mode README § Balance). The README is the design record; these constants are the
//! runtime source of truth. Rates are per hour, times in milliseconds or seconds as the suffix says.

// --- needs (0..=100) ---
pub const NEED_MAX: f32 = 100.0;
pub const FOOD_DRAIN_AWAKE_PER_H: f32 = 8.0;
pub const FOOD_DRAIN_ASLEEP_PER_H: f32 = 3.0;
pub const WATER_DRAIN_AWAKE_PER_H: f32 = 12.0;
pub const WATER_DRAIN_ASLEEP_PER_H: f32 = 4.0;
pub const SLEEP_DRAIN_AWAKE_PER_H: f32 = 10.0;
pub const SLEEP_GAIN_ASLEEP_PER_H: f32 = 25.0;
/// Happiness target T = W_FOOD x food + W_WATER x water + W_SLEEP x sleep.
pub const TARGET_W_FOOD: f32 = 0.35;
pub const TARGET_W_WATER: f32 = 0.35;
pub const TARGET_W_SLEEP: f32 = 0.30;
pub const HAPPY_DRIFT_PER_H: f32 = 8.0;
/// Food or water at 0: target 0, drift this fast, movement speed multiplied.
pub const HAPPY_DRIFT_STARVING_PER_H: f32 = 25.0;
pub const SPEED_NORMAL: f64 = 1.0;
pub const SPEED_STARVING: f64 = 0.6;
pub const LOW_NEED_TOAST_AT: f32 = 20.0;
pub const WAKE_GRACE_MS: i64 = 5 * 60 * 1000;
/// A kitten scale change at least this big is pushed to the engine.
pub const KITTEN_SCALE_PUSH_STEP: f64 = 0.05;

// --- starters ---
pub const START_CASH: u64 = 60;
pub const START_GEMS: u64 = 2;
pub const STARTER_FOOD: f32 = 80.0;
pub const STARTER_WATER: f32 = 80.0;
pub const STARTER_SLEEP: f32 = 80.0;
pub const STARTER_HAPPINESS: f32 = 70.0;
pub const STARTER_COUNT: usize = 2;

// --- interactions ---
pub const INTERACTION_COOLDOWN_MS: i64 = 60_000;
pub const ACT_COST_FOOD: f32 = 1.0;
pub const ACT_COST_WATER: f32 = 2.0;
pub const ACT_COST_SLEEP: f32 = 2.0;
pub const ACT_GAIN_HAPPY: f32 = 4.0;
pub const NAP_GAIN_HAPPY: f32 = 3.0;
pub const USER_COST_FOOD: f32 = 0.5;
pub const USER_COST_WATER: f32 = 1.0;
pub const USER_COST_SLEEP: f32 = 1.0;
pub const USER_GAIN_HAPPY: f32 = 3.0;

// --- pickups ---
pub const PICKUP_DELAY_MIN_S: f64 = 180.0;
pub const PICKUP_DELAY_MAX_S: f64 = 360.0;
pub const PICKUP_CASH_CHANCE: f64 = 0.85;
pub const PICKUP_CASH_MIN: u32 = 3;
pub const PICKUP_CASH_MAX: u32 = 10;
pub const PICKUP_GEM_MIN: u32 = 1;
pub const PICKUP_GEM_MAX: u32 = 2;
pub const PICKUP_MAX_LIVE: usize = 3;
pub const PICKUP_TIMEOUT_MS: i64 = 60_000;
/// Spawn x as a fraction of the surface width, kept off the very edges.
pub const PICKUP_X_MIN: f64 = 0.05;
pub const PICKUP_X_MAX: f64 = 0.95;
pub const CATCH_BASE: f64 = 0.05;
pub const CATCH_PER_HAPPY: f64 = 0.30;

// --- shop ---
pub const FOOD_PRICE_CASH: u64 = 15;
pub const FOOD_GAIN: f32 = 40.0;
pub const WATER_PRICE_CASH: u64 = 8;
pub const WATER_GAIN: f32 = 40.0;
pub const TREAT_PRICE_GEMS: u64 = 1;
pub const TREAT_HAPPY_GAIN: f32 = 15.0;

// --- breeding ---
pub const BREED_CHECK_EVERY_MS: i64 = 600_000;
pub const BREED_MIN_FOOD: f32 = 40.0;
pub const BREED_MIN_WATER: f32 = 40.0;
pub const BREED_MIN_SLEEP: f32 = 30.0;
pub const BREED_MIN_HAPPY: f32 = 60.0;
pub const BREED_EVENT_MIN: f64 = 0.01;
pub const BREED_EVENT_SPAN: f64 = 0.03;
pub const BREED_HAPPY_FLOOR: f64 = 60.0;
pub const BREED_HAPPY_RANGE: f64 = 40.0;
pub const PITY_STEP: f64 = 0.10;
pub const KITTEN_COLOUR_FATHER: f64 = 0.40;
pub const KITTEN_COLOUR_MOTHER: f64 = 0.40;
pub const KITTEN_TOAST: &str = "A kitten was born!";

// --- kittens ---
pub const KITTEN_SCALE_BIRTH: f64 = 0.55;
pub const KITTEN_SCALE_ADULT: f64 = 1.0;
pub const ADULT_AGE_MS: i64 = 24 * 60 * 60 * 1000;

// --- offline ---
pub const OFFLINE_CAP_H: f64 = 8.0;

// --- time ---
pub const MS_PER_H: f64 = 3_600_000.0;
