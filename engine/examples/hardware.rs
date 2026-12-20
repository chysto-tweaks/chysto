//! Prints what the engine reads about this computer and the preset it suggests.
//! Reads only.
//!
//!     cargo run --example hardware

use chysto_engine::hardware::{recommend, Hardware};

fn main() {
    let hardware = Hardware::detect();
    println!("{hardware:#?}");
    println!("{:?}", recommend(&hardware));
}