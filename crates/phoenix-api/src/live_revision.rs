use std::sync::atomic::{AtomicU64, Ordering};

static REVISION: AtomicU64 = AtomicU64::new(0);

pub fn bump() {
    REVISION.fetch_add(1, Ordering::AcqRel);
}

pub fn get() -> u64 {
    REVISION.load(Ordering::Acquire)
}

#[cfg(test)]
mod tests {
    #[test]
    fn bump_moves_the_revision() {
        let a = super::get();
        super::bump();
        assert!(super::get() > a);
    }
}
