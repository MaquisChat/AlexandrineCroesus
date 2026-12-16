pub struct SplitMix64 {
    state: u64,
}
impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }
    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        ((u128::from(self.next_u64()) * u128::from(n)) >> 64) as u64
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
    pub fn digits(&mut self, count: usize) -> String {
        (0..count)
            .map(|_| char::from(b'0' + self.below(10) as u8))
            .collect()
    }
}
pub const SEED: u64 = 0x0043_524F_4553_5553;
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}
pub fn stream(label: &str) -> SplitMix64 {
    SplitMix64::new(SEED ^ fnv1a64(label.as_bytes()))
}
pub fn canary(rng: &mut SplitMix64) -> String {
    const ALPHABET: &[u8; 36] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    let mut s = String::from("CANARY-");
    for _ in 0..8 {
        s.push(char::from(ALPHABET[rng.below(36) as usize]));
    }
    s
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn splitmix64_matches_the_published_vectors() {
        let mut a = SplitMix64::new(0);
        assert_eq!(
            [a.next_u64(), a.next_u64(), a.next_u64()],
            [0xE220A8397B1DCDAF, 0x6E789E6AA1B965F4, 0x06C45D188009454F]
        );
        let mut b = SplitMix64::new(1234567);
        assert_eq!(
            [b.next_u64(), b.next_u64(), b.next_u64()],
            [
                6457827717110365317,
                3203168211198807973,
                9817491932198370423
            ]
        );
    }
    #[test]
    fn below_takes_the_high_half_of_the_product() {
        let mut r = SplitMix64::new(0);
        assert_eq!(
            (0..8).map(|_| r.below(36)).collect::<Vec<_>>(),
            [31, 15, 0, 34, 3, 11, 6, 27]
        );
        let mut r = SplitMix64::new(0);
        assert_eq!(
            (0..5).map(|_| r.below(10)).collect::<Vec<_>>(),
            [8, 4, 0, 9, 1]
        );
        assert_eq!(SplitMix64::new(0).digits(5), "84091");
    }
    #[test]
    fn fnv1a64_matches_the_standard_vectors() {
        assert_eq!(fnv1a64(b""), 0xcbf29ce484222325);
        assert_eq!(fnv1a64(b"a"), 0xaf63dc4c8601ec8c);
        assert_eq!(fnv1a64(b"names/sample.txt"), 0x3cba715f6e19a384);
    }
    #[test]
    fn every_file_has_its_own_stream() {
        assert_eq!(stream("names/sample.txt").next_u64(), 0xE0EEA60244BC8B4C);
    }
    #[test]
    fn canary_is_the_prefix_and_eight_capitals_or_digits() {
        let mut r = SplitMix64::new(0);
        assert_eq!(canary(&mut r), "CANARY-5PA8DLG1");
        assert_eq!(canary(&mut r), "CANARY-I8O1STZS");
    }
}
