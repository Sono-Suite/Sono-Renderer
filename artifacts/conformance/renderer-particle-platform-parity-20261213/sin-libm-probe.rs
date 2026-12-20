fn main() {
    for random in [0.48023132506253075_f64, 0.39287726589552363_f64] {
        let angle = std::f64::consts::TAU * random;
        println!("random={random:.17} angle={:016x} sin={:016x} cos={:016x}", angle.to_bits(), libm::sin(angle).to_bits(), libm::cos(angle).to_bits());
    }
}