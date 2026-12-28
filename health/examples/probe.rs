//! Run inside a supervisor's boundary to check the editor's view of its budget.
use exomotion_health::Memory;

fn main() {
    let memory = Memory::sample();
    println!("Pressure {:?}  {memory:?}", memory.pressure());
    if let Some(limit) = std::env::args().nth(1) {
        let limit: u64 = limit.parse().expect("expected a byte limit");
        assert!(memory.total.is_some_and(|n| n <= limit));
        assert!(memory.available.is_some_and(|n| n <= limit));
        assert!(memory.resident.is_some_and(|n| n > 0));
    }
}
