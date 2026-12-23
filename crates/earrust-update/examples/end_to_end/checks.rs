/// Prints what was expected and counts what was not met.
#[derive(Default)]
pub struct Checks {
    met: usize,
    failed: usize,
}

impl Checks {
    pub fn expect(&mut self, what: &str, is_met: bool) {
        let (mark, count) = if is_met {
            ("ok  ", &mut self.met)
        } else {
            ("FAIL", &mut self.failed)
        };
        println!("  {mark}  {what}");
        *count += 1;
    }

    pub fn summary(&self) -> bool {
        println!("\n{} expectations met, {} failed", self.met, self.failed);
        self.failed == 0
    }
}
