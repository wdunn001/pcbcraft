//! Match interface profile leg names to board net names.
//!
//! # Rules
//! - USB-style legs with `D+` or `D-` also match `DP` and `DM` spellings on the board.
//! - A leg also matches when the board net name ends with `_` plus the full leg (for example `SDA` and `I2C_SDA`, or `CAN_H` and `BUS_CAN_H`).
//!
/// Returns whether `net_name` satisfies the profile leg `leg` (exact or USB alias).
pub fn pair_leg_matches_net(leg: &str, net_name: &str) -> bool {
    if leg == net_name {
        return true;
    }
    let leg_u = leg.to_ascii_uppercase();
    let net_u = net_name.to_ascii_uppercase();
    if leg_u.contains("D+") {
        return net_u == leg_u.replace("D+", "DP");
    }
    if leg_u.contains("D-") {
        return net_u == leg_u.replace("D-", "DM");
    }
    false
}

/// Returns whether `net_name` satisfies the profile leg `leg` for template apply and companions.
pub fn profile_leg_matches_net(leg: &str, net_name: &str) -> bool {
    if pair_leg_matches_net(leg, net_name) {
        return true;
    }
    let net_u = net_name.to_ascii_uppercase();
    let leg_u = leg.to_ascii_uppercase();
    if net_u == leg_u {
        return true;
    }
    let suffix = format!("_{leg_u}");
    net_u.ends_with(&suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_dp_leg_matches_dp_spelling_on_the_board() {
        assert!(pair_leg_matches_net("USB_D+", "USB_DP"));
        assert!(!pair_leg_matches_net("USB_D+", "PCIE_TX_DP"));
    }

    #[test]
    fn usb_dm_leg_matches_dm_spelling_on_the_board() {
        assert!(pair_leg_matches_net("USB_D-", "USB_DM"));
    }

    #[test]
    fn i2c_sda_leg_matches_a_prefixed_board_net_name() {
        assert!(profile_leg_matches_net("SDA", "I2C_SDA"));
        assert!(profile_leg_matches_net("SCL", "I2C_SCL"));
    }

    #[test]
    fn class_net_with_underscore_matches_prefixed_board_net() {
        assert!(profile_leg_matches_net("CAN_H", "BUS_CAN_H"));
        assert!(profile_leg_matches_net("CAN_H", "CAN_H"));
        assert!(profile_leg_matches_net("CAN_L", "VEHICLE_CAN_L"));
        assert!(!profile_leg_matches_net("CAN_H", "BUS_CAN_H_EXTRA"));
    }

    #[test]
    fn pcie_tx_dp_does_not_match_the_i2c_sda_leg() {
        assert!(!profile_leg_matches_net("SDA", "PCIE_TX_DP"));
    }
}
