use crate::rng::SplitMix64;
pub const US_ROUTING_NUMBER: &str = "000000000";
pub fn us_account_number(rng: &mut SplitMix64) -> String {
    rng.digits(10)
}
pub fn fr_iban(rng: &mut SplitMix64) -> String {
    format!("FR00{}", rng.digits(23))
}
pub fn card_ending(rng: &mut SplitMix64) -> String {
    format!("000{}", rng.digits(1))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_numbers_are_impossible_ones() {
        assert_eq!(US_ROUTING_NUMBER, "000000000");
        assert_eq!(us_account_number(&mut SplitMix64::new(0)), "8409131729");
        assert_eq!(
            fr_iban(&mut SplitMix64::new(0)),
            "FR0084091317293755754728869"
        );
        assert_eq!(card_ending(&mut SplitMix64::new(0)), "0008");
    }
}
