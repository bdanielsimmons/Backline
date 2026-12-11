//! One small random-number maker (xorshift64) for the drills, EAR AND VOICE, the reading lines and the plucked
//! strings: quick, and the same numbers from the same seed every time, so a question can be played again on the
//! same root and the tests can go through every case. (Shuffling the queue uses playback.rs's own.)

#[derive(Clone)]
pub struct Rng(pub u64);

impl Rng {
    /// From a seed, mixed so nearby seeds start far apart (never 0, which would stay 0).
    pub fn new(seed: u64) -> Rng {
        Rng((seed ^ 0x9E37_79B9_7F4A_7C15) | 1)
    }

    /// Seeded from the clock.
    pub fn seeded() -> Rng {
        Rng(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(7))
    }

    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// 0 up to (not including) `n`.
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// `a` to `b`, both included.
    pub fn int(&mut self, a: i32, b: i32) -> i32 {
        if b <= a {
            return a;
        }
        a + (self.next() % (b - a + 1) as u64) as i32
    }

    /// 0.0 up to 1.0.
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// An index into `w`, each as likely as its weight.
    pub fn pick_weighted(&mut self, w: &[u32]) -> usize {
        let total: u32 = w.iter().sum();
        let mut r = (self.next() % total.max(1) as u64) as u32;
        for (i, x) in w.iter().enumerate() {
            if r < *x {
                return i;
            }
            r -= x;
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_numbers() {
        // the sequence every drill and reading line was made with: these must never change
        let mut r = Rng(1);
        assert_eq!(r.next(), 1082269761);
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        assert_eq!((0..5).map(|_| a.next()).collect::<Vec<_>>(), (0..5).map(|_| b.next()).collect::<Vec<_>>());
        assert!((0..1000).map(|_| a.unit()).all(|u| (0.0..1.0).contains(&u)));
        assert!((0..1000).map(|_| a.int(3, 5)).all(|n| (3..=5).contains(&n)));
        assert_eq!(a.pick_weighted(&[0, 5, 0]), 1);
    }
}
