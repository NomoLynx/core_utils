use std::cell::Cell;
use std::time::{SystemTime, UNIX_EPOCH};

thread_local! {
static STATE: Cell<u64> = Cell::new(seed());
}

fn seed() -> u64 {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();

    let nanos = duration.as_nanos() as u64;
    let pid = std::process::id() as u64;
    let addr_mix = (&duration as *const _) as usize as u64;
    let mixed = nanos ^ pid.rotate_left(13) ^ addr_mix.rotate_right(7);

    if mixed == 0 {
        0x9E37_79B9_7F4A_7C15
    } else {
        mixed
    }
}

fn next_u64() -> u64 {
    STATE.with(|state| {
        let mut x = state.get();
        // xorshift64* PRNG step (fast, non-cryptographic).
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        state.set(x);
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    })
}

pub fn random_u32() -> u32 {
    (next_u64() >> 32) as u32
}

pub fn random_u64() -> u64 {
    next_u64()
}

pub fn random_f32() -> f32 {
    // Use the top 24 random bits (f32 mantissa precision) and scale to [0, 1).
    let bits = (next_u64() >> 40) as u32;
    bits as f32 * (1.0_f32 / (1_u32 << 24) as f32)
}

pub fn random_f64() -> f64 {
    // Use the top 53 random bits (f64 mantissa precision) and scale to [0, 1).
    let bits = next_u64() >> 11;
    bits as f64 * (1.0_f64 / (1_u64 << 53) as f64)
}

pub fn random_range_u32(start: u32, end_exclusive: u32) -> u32 {
    assert!(
        start < end_exclusive,
        "start must be less than end_exclusive"
    );

    let width = (end_exclusive - start) as u64;
    let value = next_u64() % width;
    start + value as u32
}
