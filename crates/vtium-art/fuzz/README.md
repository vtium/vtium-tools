# Fuzzing the art reader

Run `cargo +nightly fuzz run --fuzz-dir crates/vtium-art/fuzz ansi -- -max_total_time=60` from the repository's root, with cargo-fuzz installed. The target reads arbitrary DOS art and SAUCE metadata, checks grid bounds, and prints the first and last rows. Only SGR controls may survive in a row. `seeds/ansi` holds two small files to start from.
