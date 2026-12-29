//! Match differential-pair profile leg names to board net names.
//!
//! # Rules
//! - USB-style legs with `D+` or `D-` also match `DP` and `DM` spellings on the board.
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
}
