//! One addon in memory, no matter where it was read from.

/// The largest file or addon we accept. Real addons stay below this.
pub const MAX_SIZE: u64 = 1_000_000_000;
