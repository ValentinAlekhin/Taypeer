//! Private worker for public synthetic UI fixtures only.
fn main() {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let result = match arguments.as_slice() {
        [argument] if argument == "__public_fixture_worker" => {
            taypeer_runtime::run_test_worker(std::io::stdin(), std::io::stdout())
        }
        [argument] if argument == "__worker" => {
            taypeer_runtime::run_test_portable_worker(std::io::stdin(), std::io::stdout())
        }
        _ => std::process::exit(2),
    };
    std::process::exit(if result.is_ok() { 0 } else { 1 });
}
