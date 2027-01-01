// Land-pattern dimensions read from Figure 11-1 on page 45 of the module datasheet.

pub const WROOM_LAND_DRAWING: &str =
    "Figure 11-1 ESP32-S3-WROOM-1 Recommended PCB Land Pattern, page 45";
pub const WROOM_BODY_LENGTH_MM: f64 = 25.5;
pub const WROOM_BODY_WIDTH_MM: f64 = 18.0;
pub const WROOM_BODY_OFFSET_Y_MM: f64 = -3.0;
pub const WROOM_ANTENNA_ZONE_MM: f64 = 5.95;
pub const WROOM_KEEPOUT_X_MIN_MM: f64 = -9.0;
pub const WROOM_KEEPOUT_X_MAX_MM: f64 = 9.0;
pub const WROOM_KEEPOUT_Y_MIN_MM: f64 = -15.75;
pub const WROOM_KEEPOUT_Y_MAX_MM: f64 = -9.8;
pub const WROOM_EXPOSED_WIDTH_MM: f64 = 3.7;
pub const WROOM_EXPOSED_LENGTH_MM: f64 = 3.7;
/// Thermal pad centre: 7.5 mm from the left body edge on the land-pattern figure.
pub const WROOM_EXPOSED_CENTER_X_MM: f64 = -1.5;
/// Thermal pad centre: 10.29 mm above the bottom body edge on the land-pattern figure.
pub const WROOM_EXPOSED_CENTER_Y_MM: f64 = -0.54;
