/// Sum a deterministic score over a batch of integer record IDs.
#[unsafe(no_mangle)]
pub extern "C" fn score(start: u32, count: u32) -> u64 {
    (0..count)
        .map(|offset| {
            let id = u64::from(start) + u64::from(offset);
            (id * 37 % 1009) * (id % 97 + 1)
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_records_from_the_requested_start() {
        assert_eq!(score(0, 0), 0);
        assert_eq!(score(1, 2), 37 * 2 + 74 * 3);
        assert_eq!(score(0, 1000), score(0, 600) + score(600, 400));
    }
}
