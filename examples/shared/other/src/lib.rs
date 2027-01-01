language::catalog!();

pub fn summary(count: usize) -> String {
    text::device::summary!(count = count, limit = 8)
}
